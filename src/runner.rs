use std::collections::HashSet;
use std::io::{self, IsTerminal, Write};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use ssdai::breaker::CircuitBreaker;
use ssdai::cli::ExceedPolicy;
use ssdai::config::{normalize_exe_stem, AppConfig};
use ssdai::model::{
    format_bytes, GuardMode, LogicalTree, ProcessTag, SwapSeverity, WearReceipt,
};
use ssdai::telemetry::LiveTelemetryCollector;
use ssdai::tui::receipt::{render_wear_receipt_ansi, render_wear_receipt_markdown};

const FIVE_GIB: u64 = 5 * 1024 * 1024 * 1024;

const COMPANION_DAEMONS: &[&str] = &["ollama", "llama-server", "vllm", "lmstudio"];

/// Runs a wrapped AI command/script under a strict SSD write budget and prints an SSD Wear Receipt.
pub fn run_wrapped_command(
    cfg: AppConfig,
    budget_bytes: u64,
    on_exceed: Option<ExceedPolicy>,
    share: bool,
    include_daemon: bool,
    cmd: &[String],
) -> i32 {
    if cmd.is_empty() {
        eprintln!("ssdai run: missing command to execute");
        return 2;
    }

    let is_tty = io::stdin().is_terminal() && io::stderr().is_terminal();
    let policy = on_exceed.unwrap_or(if is_tty {
        ExceedPolicy::Freeze
    } else {
        ExceedPolicy::Kill
    });

    let command_label = cmd.join(" ");
    let invoked_stem = normalize_exe_stem(&cmd[0]);
    let track_companion = include_daemon
        || matches!(
            invoked_stem.as_str(),
            "ollama" | "claude" | "aider" | "codex" | "python" | "python3" | "node"
        );

    let mut telemetry = LiveTelemetryCollector::new(cfg.clone());
    let ancestors = telemetry.ancestor_pids_of_self();
    let mut breaker = CircuitBreaker::new_live(cfg.clone(), ancestors);

    // Take baseline snapshot before spawning child so pre-existing daemon bytes are zeroed.
    let initial_snap = telemetry.poll(&HashSet::new());
    let mut companion_baselines: std::collections::HashMap<u32, (String, u64)> =
        std::collections::HashMap::new();
    if track_companion {
        for t in &initial_snap.trees {
            let stem = normalize_exe_stem(&t.name);
            if COMPANION_DAEMONS.iter().any(|d| stem.contains(d)) {
                companion_baselines.insert(t.root_pid, (t.name.clone(), t.session_written_bytes));
            }
        }
    }

    let mut child_cmd = Command::new(&cmd[0]);
    if cmd.len() > 1 {
        child_cmd.args(&cmd[1..]);
    }
    child_cmd
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        child_cmd.process_group(0);
    }

    let mut child: Child = match child_cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ssdai run: failed to launch '{}': {}", cmd[0], e);
            return 127;
        }
    };

    let child_pid = child.id();

    #[cfg(windows)]
    let _job_guard = WinJobGuard::attach_to_child(&child);

    let started = Instant::now();
    let mut current_budget = budget_bytes;
    let mut child_written_bytes: u64 = 0;
    let mut companion_daemon_name: Option<String> = None;
    let mut companion_written_bytes: u64 = 0;
    let mut peak_write_bps: u64 = 0;
    let mut peak_swap_out_mb_per_min: f64 = 0.0;
    let mut thrash_events: u32 = 0;
    let mut was_in_thrash = false;
    let mut was_frozen_or_stopped = false;
    let mut prevented_bytes_est: u64 = 0;
    let mut warned_current_tier = false;
    let exit_code: i32;

    loop {
        thread::sleep(Duration::from_millis(250));

        let frozen_set = breaker.frozen_root_pids();
        let snap = telemetry.poll(&frozen_set);

        if snap.swap.swap_out_mb_per_min > peak_swap_out_mb_per_min {
            peak_swap_out_mb_per_min = snap.swap.swap_out_mb_per_min;
        }
        if snap.swap.severity == SwapSeverity::Thrashing {
            if !was_in_thrash {
                thrash_events = thrash_events.saturating_add(1);
                was_in_thrash = true;
            }
        } else {
            was_in_thrash = false;
        }

        // Locate child tree(s): either rooted at child_pid or containing child_pid as a member.
        let mut tick_child_written: u64 = 0;
        let mut tick_write_bps: u64 = 0;
        let mut matched_trees: Vec<LogicalTree> = Vec::new();

        for t in &snap.trees {
            let is_target = t.root_pid == child_pid
                || t.member_pids.iter().any(|(pid, _)| *pid == child_pid);
            if is_target {
                tick_child_written = tick_child_written.saturating_add(t.session_written_bytes);
                tick_write_bps = tick_write_bps.saturating_add(t.write_bps);
                matched_trees.push(t.clone());
            } else if track_companion {
                let stem = normalize_exe_stem(&t.name);
                if COMPANION_DAEMONS.iter().any(|d| stem.contains(d)) && t.tag == ProcessTag::Ai {
                    let base = companion_baselines
                        .get(&t.root_pid)
                        .map(|(_, b)| *b)
                        .unwrap_or(0);
                    let delta = t.session_written_bytes.saturating_sub(base);
                    if delta >= companion_written_bytes && delta > 0 {
                        companion_written_bytes = delta;
                        companion_daemon_name = Some(t.name.clone());
                        tick_write_bps = tick_write_bps.saturating_add(t.write_bps);
                    }
                }
            }
        }

        if tick_child_written > child_written_bytes {
            child_written_bytes = tick_child_written;
        }
        if tick_write_bps > peak_write_bps {
            peak_write_bps = tick_write_bps;
        }

        let metered_bytes = if include_daemon {
            child_written_bytes.saturating_add(companion_written_bytes)
        } else {
            child_written_bytes
        };

        if current_budget > 0 && metered_bytes >= current_budget {
            match policy {
                ExceedPolicy::Warn => {
                    if !warned_current_tier {
                        eprintln!(
                            "\n\x1b[33;1m⚠ [ssdai]\x1b[0m Write budget exceeded ({} / {}), continuing (--on-exceed warn).",
                            format_bytes(metered_bytes),
                            format_bytes(current_budget)
                        );
                        warned_current_tier = true;
                    }
                }
                ExceedPolicy::Kill => {
                    was_frozen_or_stopped = true;
                    prevented_bytes_est = peak_write_bps.max(10 * 1024 * 1024).saturating_mul(3600);
                    terminate_wrapped_workload(
                        &mut child,
                        child_pid,
                        &matched_trees,
                        &mut breaker,
                    );
                    exit_code = 78;
                    break;
                }
                ExceedPolicy::Freeze => {
                    was_frozen_or_stopped = true;
                    let est = peak_write_bps.max(10 * 1024 * 1024).saturating_mul(3600);
                    if est > prevented_bytes_est {
                        prevented_bytes_est = est;
                    }

                    freeze_wrapped_workload(child_pid, &matched_trees, &mut breaker);

                    eprintln!(
                        "\n\x1b[36;1m❄ [HEALTH-SSDAI CIRCUIT BREAKER]\x1b[0m Workload FROZEN at \x1b[1m{}\x1b[0m (Budget: {}).",
                        format_bytes(metered_bytes),
                        format_bytes(current_budget)
                    );
                    eprint!(
                        "  SSD writes paused at 0 MB/s. Type \x1b[32;1m[R]\x1b[0m + Enter to Resume (+5 GB) or \x1b[31;1m[K]\x1b[0m + Enter to Stop & Print Receipt: "
                    );
                    let _ = io::stderr().flush();

                    let mut line = String::new();
                    let read_ok = io::stdin().read_line(&mut line).is_ok();
                    let choice = line.trim().to_ascii_lowercase();

                    if read_ok && choice.starts_with('r') {
                        resume_wrapped_workload(child_pid, &matched_trees, &mut breaker);
                        current_budget = current_budget.saturating_add(FIVE_GIB);
                        warned_current_tier = false;
                        eprintln!(
                            "\x1b[32;1m▶ [ssdai]\x1b[0m Resumed workload. New write budget: {}.",
                            format_bytes(current_budget)
                        );
                    } else {
                        terminate_wrapped_workload(
                            &mut child,
                            child_pid,
                            &matched_trees,
                            &mut breaker,
                        );
                        exit_code = 78;
                        break;
                    }
                }
            }
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                exit_code = status.code().unwrap_or(1);
                break;
            }
            Ok(None) => {}
            Err(_) => {
                exit_code = 1;
                break;
            }
        }
    }

    let receipt = WearReceipt {
        command_label,
        duration_secs: started.elapsed().as_secs_f64(),
        child_written_bytes,
        companion_daemon_name,
        companion_written_bytes,
        peak_write_bps,
        peak_swap_out_mb_per_min,
        thrash_events,
        was_frozen_or_stopped,
        budget_bytes: current_budget,
        prevented_bytes_est,
    };

    eprintln!("\n{}", render_wear_receipt_ansi(&receipt));
    if share {
        eprintln!("{}\n", render_wear_receipt_markdown(&receipt));
    }

    let _ = GuardMode::ArmedAi;
    exit_code
}

fn freeze_wrapped_workload(
    child_pid: u32,
    matched_trees: &[LogicalTree],
    breaker: &mut CircuitBreaker,
) {
    #[cfg(unix)]
    unsafe {
        let _ = libc::killpg(child_pid as i32, libc::SIGSTOP);
    }
    for t in matched_trees {
        let _ = breaker.manual_freeze_tree(t, "ssdai run write budget exceeded");
    }
    let _ = child_pid;
}

fn resume_wrapped_workload(
    child_pid: u32,
    matched_trees: &[LogicalTree],
    breaker: &mut CircuitBreaker,
) {
    for t in matched_trees {
        let _ = breaker.resume_tree(t.root_pid);
    }
    let _ = breaker.resume_tree(child_pid);
    #[cfg(unix)]
    unsafe {
        let _ = libc::killpg(child_pid as i32, libc::SIGCONT);
    }
}

fn terminate_wrapped_workload(
    child: &mut Child,
    child_pid: u32,
    matched_trees: &[LogicalTree],
    breaker: &mut CircuitBreaker,
) {
    for t in matched_trees {
        let _ = breaker.kill_tree(t);
        let _ = breaker.resume_tree(t.root_pid);
    }
    #[cfg(unix)]
    unsafe {
        let _ = libc::killpg(child_pid as i32, libc::SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = breaker.resume_tree(child_pid);
}

#[cfg(windows)]
struct WinJobGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl WinJobGuard {
    fn attach_to_child(child: &Child) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use std::ptr::null;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};

        unsafe {
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return None;
            }
            let proc_handle = child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
            if AssignProcessToJobObject(job, proc_handle) == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self { handle: job })
        }
    }
}

#[cfg(windows)]
impl Drop for WinJobGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}
