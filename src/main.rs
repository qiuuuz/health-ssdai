mod runner;

use std::collections::HashSet;
use std::process;
use std::thread;
use std::time::Duration;

use clap::Parser;
use ssdai::breaker::CircuitBreaker;
use ssdai::cli::{parse_human_bytes, Cli, Commands};
use ssdai::config::AppConfig;
use ssdai::model::{format_bytes, BreakerAction, GuardMode, LogicalTree, SystemSnapshot};
use ssdai::telemetry::LiveTelemetryCollector;
use ssdai::tui::demo::DemoSimulator;
use ssdai::tui::receipt::render_check_card_ansi;
use ssdai::tui::{run_tui_with_backend, TuiBackend};

struct LiveTuiBackend {
    telemetry: LiveTelemetryCollector,
    breaker: CircuitBreaker,
}

impl TuiBackend for LiveTuiBackend {
    fn next_snapshot(&mut self, mode: GuardMode) -> (SystemSnapshot, Vec<BreakerAction>) {
        let frozen = self.breaker.frozen_root_pids();
        let mut snap = self.telemetry.poll(&frozen);
        let actions = self.breaker.evaluate_snapshot(&mut snap, mode, false);
        (snap, actions)
    }

    fn freeze_tree(&mut self, tree: &LogicalTree) -> Result<String, String> {
        self.breaker
            .manual_freeze_tree(tree, "manual TUI freeze [F]")
            .map(|_| format!("❄ Frozen {} (PID {})", tree.name, tree.root_pid))
    }

    fn resume_tree(&mut self, root_pid: u32) -> Result<String, String> {
        self.breaker
            .resume_tree(root_pid)
            .map(|_| format!("▶ Resumed PID {}", root_pid))
    }

    fn kill_tree(&mut self, tree: &LogicalTree) -> Result<String, String> {
        self.breaker
            .kill_tree(tree)
            .map(|_| format!("✕ Terminated {} (PID {})", tree.name, tree.root_pid))
    }

    fn bump_budget(&mut self, root_pid: u32, add_bytes: u64) {
        self.telemetry.bump_budget(root_pid, add_bytes);
    }
}

fn main() {
    let cli = Cli::parse();
    let mut cfg = AppConfig::load_or_default();

    let exit_code = match cli.command {
        None => run_app(cfg, cli.demo, None, false, false, None, false),
        Some(Commands::App {
            budget,
            guard_all,
            monitor_only,
            port,
            no_open,
        }) => run_app(
            cfg,
            cli.demo,
            budget,
            guard_all,
            monitor_only,
            port,
            no_open,
        ),
        Some(Commands::Top {
            budget,
            guard_all,
            monitor_only,
            theme,
        }) => run_top(cfg, cli.demo, budget, guard_all, monitor_only, theme),
        Some(Commands::Check { json }) => run_check(cfg, json),
        Some(Commands::Status) => run_status(cfg),
        Some(Commands::Watch {
            budget,
            interval_ms,
            guard_all,
            freeze_on_thrash,
        }) => {
            if let Some(b) = budget {
                match parse_human_bytes(&b) {
                    Ok(bytes) => cfg.default_budget_bytes = bytes,
                    Err(e) => {
                        eprintln!("Invalid --budget: {}", e);
                        process::exit(2);
                    }
                }
            }
            if let Some(ms) = interval_ms {
                cfg.poll_interval_ms = ms.max(250);
            }
            run_watch(cfg, guard_all, freeze_on_thrash)
        }
        Some(Commands::Run {
            budget,
            on_exceed,
            include_daemon,
            cmd,
        }) => {
            let budget_bytes = match budget {
                Some(b) => match parse_human_bytes(&b) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        eprintln!("Invalid --budget: {}", e);
                        process::exit(2);
                    }
                },
                None => cfg.default_budget_bytes,
            };
            runner::run_wrapped_command(cfg, budget_bytes, on_exceed, include_daemon, &cmd)
        }
        Some(Commands::Resume { pid, all }) => run_resume(cfg, pid, all),
    };

    if exit_code != 0 {
        process::exit(exit_code);
    }
}

fn run_app(
    mut cfg: AppConfig,
    demo: bool,
    budget: Option<String>,
    guard_all: bool,
    monitor_only: bool,
    port: Option<u16>,
    no_open: bool,
) -> i32 {
    if let Some(b) = budget {
        match parse_human_bytes(&b) {
            Ok(bytes) => cfg.default_budget_bytes = bytes,
            Err(e) => {
                eprintln!("Invalid --budget: {}", e);
                return 2;
            }
        }
    }

    let initial_mode = if monitor_only {
        GuardMode::MonitorOnly
    } else if guard_all {
        GuardMode::ArmedAll
    } else {
        GuardMode::ArmedAi
    };

    match ssdai::gui::launch_desktop_app(cfg, demo, initial_mode, port, no_open) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("ssdai desktop app error: {}", e);
            1
        }
    }
}

fn run_top(
    mut cfg: AppConfig,
    demo: bool,
    budget: Option<String>,
    guard_all: bool,
    monitor_only: bool,
    theme: Option<String>,
) -> i32 {
    if let Some(b) = budget {
        match parse_human_bytes(&b) {
            Ok(bytes) => cfg.default_budget_bytes = bytes,
            Err(e) => {
                eprintln!("Invalid --budget: {}", e);
                return 2;
            }
        }
    }
    if let Some(t) = theme {
        cfg.default_theme = t;
    }

    let initial_mode = if monitor_only {
        GuardMode::MonitorOnly
    } else if guard_all {
        GuardMode::ArmedAll
    } else {
        GuardMode::ArmedAi
    };

    let res = if demo {
        let mut sim = DemoSimulator::new();
        run_tui_with_backend(&mut sim, cfg, initial_mode, true)
    } else {
        let mut telemetry = LiveTelemetryCollector::new(cfg.clone());
        let ancestors = telemetry.ancestor_pids_of_self();
        let breaker = CircuitBreaker::new_live(cfg.clone(), ancestors);
        let mut live = LiveTuiBackend { telemetry, breaker };
        run_tui_with_backend(&mut live, cfg, initial_mode, false)
    };

    match res {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("ssdai TUI error: {}", e);
            1
        }
    }
}

fn run_check(cfg: AppConfig, as_json: bool) -> i32 {
    let mut telemetry = LiveTelemetryCollector::new(cfg);
    let snap = telemetry.poll(&HashSet::new());
    if as_json {
        let (grade, verdict) = snap.smart.endurance_grade(&snap.swap);
        let payload = serde_json::json!({
            "smart": snap.smart,
            "swap": snap.swap,
            "grade": grade,
            "verdict": verdict,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_default()
        );
    } else {
        println!("{}", render_check_card_ansi(&snap.smart, &snap.swap));
    }
    0
}

fn run_status(cfg: AppConfig) -> i32 {
    let mut telemetry = LiveTelemetryCollector::new(cfg.clone());
    let ancestors = telemetry.ancestor_pids_of_self();
    let breaker = CircuitBreaker::new_live(cfg, ancestors);

    // Two brief polls 300ms apart to measure live write rates cleanly.
    let frozen = breaker.frozen_root_pids();
    let _ = telemetry.poll(&frozen);
    thread::sleep(Duration::from_millis(300));
    let snap = telemetry.poll(&frozen);

    println!(
        "🛡 HEALTH-SSDAI Status — RAM: {:.0}% | Swap: +{:.0} MB/min | Active Trees: {}",
        snap.swap.ram_pct(),
        snap.swap.swap_out_mb_per_min,
        snap.trees.len()
    );

    if !breaker.orphan_entries().is_empty() {
        println!("\n❄ Frozen Process Trees in Ledger (run `ssdai resume --all` to thaw):");
        for entry in breaker.orphan_entries() {
            println!(
                "  - PID {} ({}) — frozen at {} ({})",
                entry.root_pid,
                entry.name,
                format_bytes(entry.written_bytes_at_freeze),
                entry.reason
            );
        }
    }

    println!("\nTop Active Process Trees:");
    println!(
        "  {:<7} {:<24} {:<5} {:<11} {:<12} STATUS",
        "PID", "PROCESS", "TAG", "RAM", "WRITE/s"
    );
    for t in snap.trees.iter().take(10) {
        println!(
            "  {:<7} {:<24} {:<5} {:<11} {:<12} {}",
            t.root_pid,
            t.name.chars().take(24).collect::<String>(),
            t.tag.label(),
            format_bytes(t.rss_bytes),
            format!("{}/s", format_bytes(t.write_bps)),
            t.status.label()
        );
    }
    0
}

fn run_watch(cfg: AppConfig, guard_all: bool, freeze_on_thrash: bool) -> i32 {
    let mode = if guard_all {
        GuardMode::ArmedAll
    } else {
        GuardMode::ArmedAi
    };
    let interval = Duration::from_millis(cfg.poll_interval_ms.max(250));
    let mut telemetry = LiveTelemetryCollector::new(cfg.clone());
    let ancestors = telemetry.ancestor_pids_of_self();
    let mut breaker = CircuitBreaker::new_live(cfg.clone(), ancestors);

    println!(
        "🛡 HEALTH-SSDAI Watchdog active [{}] | Budget: {} | Poll: {}ms (Ctrl+C to stop)",
        mode.label(),
        format_bytes(cfg.default_budget_bytes),
        interval.as_millis()
    );

    loop {
        let frozen = breaker.frozen_root_pids();
        let mut snap = telemetry.poll(&frozen);
        let actions = breaker.evaluate_snapshot(&mut snap, mode, freeze_on_thrash);

        for act in actions {
            match act {
                BreakerAction::Frozen {
                    root_pid,
                    name,
                    written_bytes,
                    budget_bytes,
                    prevented_hour_bytes,
                } => {
                    println!(
                        "❄ FROZEN {} (PID {}) at {} / {} — est. {}/hr SSD wear prevented. Resume with `ssdai resume {}`",
                        name,
                        root_pid,
                        format_bytes(written_bytes),
                        format_bytes(budget_bytes),
                        format_bytes(prevented_hour_bytes),
                        root_pid
                    );
                }
                BreakerAction::Warned {
                    root_pid,
                    name,
                    reason,
                } => {
                    println!("▲ WARN {} (PID {}): {}", name, root_pid, reason);
                }
                _ => {}
            }
        }

        thread::sleep(interval);
    }
}

fn run_resume(cfg: AppConfig, pid: Option<u32>, all: bool) -> i32 {
    let mut telemetry = LiveTelemetryCollector::new(cfg.clone());
    let ancestors = telemetry.ancestor_pids_of_self();
    let mut breaker = CircuitBreaker::new_live(cfg, ancestors);

    if all {
        let results = breaker.resume_all();
        if results.is_empty() {
            println!("No frozen process trees found in ledger.");
            return 0;
        }
        let mut had_err = false;
        for res in results {
            match res {
                Ok(BreakerAction::Resumed { root_pid, name }) => {
                    println!("▶ Resumed {} (PID {})", name, root_pid);
                }
                Ok(_) => {}
                Err(e) => {
                    eprintln!("Error: {}", e);
                    had_err = true;
                }
            }
        }
        return if had_err { 1 } else { 0 };
    }

    match pid {
        Some(target) => match breaker.resume_tree(target) {
            Ok(BreakerAction::Resumed { root_pid, name }) => {
                println!("▶ Resumed {} (PID {})", name, root_pid);
                0
            }
            Ok(_) => 0,
            Err(e) => {
                eprintln!("ssdai resume error: {}", e);
                1
            }
        },
        None => {
            eprintln!("Usage: ssdai resume <PID>  OR  ssdai resume --all");
            2
        }
    }
}
