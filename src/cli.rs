use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ExceedPolicy {
    /// Suspend/freeze the workload tree in place (default on interactive TTY).
    Freeze,
    /// Terminate the workload tree and print the SSD Wear Receipt.
    Kill,
    /// Only emit warnings; never stop the workload.
    Warn,
}

#[derive(Debug, Parser)]
#[command(
    name = "ssdai",
    version,
    about = "HEALTH-SSDAI — SSD circuit breaker, swap-thrashing guard & desktop monitor for AI workloads",
    long_about = "Protects NVMe/SSD lifespan (TBW) from runaway AI coding agents and local LLM swap thrashing across Windows, macOS, and Linux."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Launch in zero-write Simulation Mode (safe evaluation without touching real processes).
    #[arg(long, global = true)]
    pub demo: bool,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Launch the Apple Liquid Glass standalone desktop app (default when double-clicking ssdai).
    #[command(alias = "gui")]
    App {
        /// Per-tree SSD write budget (e.g. `10GB`, `500MB`).
        #[arg(short, long)]
        budget: Option<String>,
        /// Auto-freeze all non-protected processes, not just AI-tagged trees.
        #[arg(long, conflicts_with = "monitor_only")]
        guard_all: bool,
        /// Start in passive monitor mode (warnings only, manual freeze still works).
        #[arg(long)]
        monitor_only: bool,
        /// Optional fixed localhost port (defaults to an ephemeral loopback port).
        #[arg(long)]
        port: Option<u16>,
        /// Start local app server without automatically opening the desktop window.
        #[arg(long)]
        no_open: bool,
    },
    /// Launch the interactive terminal dashboard (TUI).
    Top {
        /// Per-tree SSD write budget (e.g. `10GB`, `500MB`, `1.5TB`).
        #[arg(short, long)]
        budget: Option<String>,
        /// Auto-freeze all non-protected processes, not just AI-tagged trees.
        #[arg(long, conflicts_with = "monitor_only")]
        guard_all: bool,
        /// Start in passive monitor mode (warnings only, manual [F] freeze still works).
        #[arg(long)]
        monitor_only: bool,
        /// Initial color theme (`apple`, `slate`, `mocha`, `nord`).
        #[arg(short, long)]
        theme: Option<String>,
    },
    /// Print an instant zero-admin NVMe SMART Health & AI Endurance Grade Card.
    Check {
        /// Emit machine-readable JSON instead of the terminal card.
        #[arg(long)]
        json: bool,
    },
    /// Show a one-shot snapshot of active top writers and any frozen process trees.
    Status,
    /// Run headless background SSD guard with native OS desktop notifications.
    Watch {
        /// Per-tree SSD write budget (e.g. `10GB`, `500MB`).
        #[arg(short, long)]
        budget: Option<String>,
        /// Poll interval in milliseconds.
        #[arg(long)]
        interval_ms: Option<u64>,
        /// Auto-freeze all non-protected processes, not just AI-tagged trees.
        #[arg(long)]
        guard_all: bool,
        /// Also auto-freeze top-RSS compute AI process on sustained severe swap thrashing.
        #[arg(long)]
        freeze_on_thrash: bool,
    },
    /// Wrap a specific AI command/script with a write budget and print a session wear summary.
    Run {
        /// Session write budget for this command (default from config: `10GB`).
        #[arg(short, long)]
        budget: Option<String>,
        /// Action when budget is exceeded (defaults to `freeze` on TTY, `kill` on headless CI).
        #[arg(long, value_enum)]
        on_exceed: Option<ExceedPolicy>,
        /// Also allow freezing an active companion AI daemon (e.g. `ollama serve`) on budget breach.
        #[arg(long)]
        include_daemon: bool,
        /// Target command and arguments to run.
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        cmd: Vec<String>,
    },
    /// Thaw/unfreeze a frozen process tree by root PID, or `--all` tracked in the crash ledger.
    Resume {
        /// Root PID of the frozen process tree.
        pid: Option<u32>,
        /// Resume all surviving frozen process trees recorded in `frozen_ledger.json`.
        #[arg(long)]
        all: bool,
    },
}

/// Parses human-friendly byte strings (`"10GB"`, `"500MB"`, `"1.5TB"`, `"256KB"`, `"4096"`).
/// Uses binary powers (`1024`) so `"10GB"` / `"10GiB"` matches OS memory/file counters intuitively.
pub fn parse_human_bytes(input: &str) -> Result<u64, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("byte value cannot be empty".to_string());
    }

    let split_idx = trimmed
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '_')
        .unwrap_or(trimmed.len());

    let num_part = trimmed[..split_idx].replace('_', "");
    let unit_part = trimmed[split_idx..].trim().to_ascii_uppercase();

    let value: f64 = num_part
        .parse()
        .map_err(|_| format!("invalid number '{}' in '{}'", num_part, input))?;

    if !value.is_finite() || value < 0.0 {
        return Err(format!("byte size must be non-negative: '{}'", input));
    }

    let mult: f64 = match unit_part.as_str() {
        "" | "B" => 1.0,
        "K" | "KB" | "KIB" => 1024.0,
        "M" | "MB" | "MIB" => 1024.0 * 1024.0,
        "G" | "GB" | "GIB" => 1024.0 * 1024.0 * 1024.0,
        "T" | "TB" | "TIB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        other => return Err(format!("unknown byte unit '{}' in '{}'", other, input)),
    };

    let bytes = value * mult;
    if bytes > (u64::MAX as f64) {
        return Err(format!("byte value too large: '{}'", input));
    }

    Ok(bytes.round() as u64)
}
