use serde::{Deserialize, Serialize};

/// Semantic classification of a logical process tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProcessTag {
    Ai,
    Dev,
    System,
    Other,
}

impl ProcessTag {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ai => "AI",
            Self::Dev => "DEV",
            Self::System => "SYS",
            Self::Other => "APP",
        }
    }
}

/// Active protection scope for the SSD circuit breaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuardMode {
    /// Auto-freeze only AI-tagged trees exceeding write budget (safe default).
    ArmedAi,
    /// Auto-freeze any non-protected tree exceeding write budget.
    ArmedAll,
    /// Never auto-freeze; emit warnings and allow manual [F] freeze.
    MonitorOnly,
}

impl GuardMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::ArmedAi => Self::ArmedAll,
            Self::ArmedAll => Self::MonitorOnly,
            Self::MonitorOnly => Self::ArmedAi,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ArmedAi => "ARMED (AI)",
            Self::ArmedAll => "ARMED (ALL)",
            Self::MonitorOnly => "MONITOR ONLY",
        }
    }
}

/// Current circuit-breaker state of a logical process tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TreeStatus {
    Safe,
    HighIo,
    ExceededWarn,
    Frozen,
    Killed,
}

impl TreeStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Safe => "● SAFE",
            Self::HighIo => "▲ HIGH I/O",
            Self::ExceededWarn => "⚠ OVER BUDGET",
            Self::Frozen => "❄ FROZEN",
            Self::Killed => "✕ KILLED",
        }
    }
}

/// Aggregated metrics for an application or AI root process and all its descendants.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogicalTree {
    pub root_pid: u32,
    pub root_start_time: u64,
    pub name: String,
    pub display_command: String,
    /// Active `(pid, process_start_time)` members currently alive in this tree.
    pub member_pids: Vec<(u32, u64)>,
    pub child_count: usize,
    pub tag: ProcessTag,
    pub is_ide_or_shell: bool,
    /// Rolling write speed in bytes/second.
    pub write_bps: u64,
    /// Cumulative bytes written during this session, including exited child processes.
    pub session_written_bytes: u64,
    /// Configured write budget in bytes before circuit-breaker action.
    pub budget_bytes: u64,
    /// Total resident memory (RSS) across alive processes in this tree.
    pub rss_bytes: u64,
    pub status: TreeStatus,
    /// True when the OS denies per-process I/O counters (e.g. foreign UID on macOS/Linux).
    pub unreadable_io: bool,
}

impl LogicalTree {
    pub fn budget_ratio(&self) -> f64 {
        if self.budget_bytes == 0 {
            return 0.0;
        }
        (self.session_written_bytes as f64) / (self.budget_bytes as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SwapSeverity {
    Normal,
    Elevated,
    Thrashing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwapMetrics {
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_total_bytes: u64,
    /// Monotonic kernel swap-out / page-out rate in bytes/sec.
    pub swap_out_bps: u64,
    pub swap_out_mb_per_min: f64,
    pub sustained_thrash_secs: u64,
    pub severity: SwapSeverity,
    /// Highest-RSS AI process tree `(root_pid, name, rss_bytes)` likely driving memory pressure.
    pub top_ai_culprit: Option<(u32, String, u64)>,
}

impl Default for SwapMetrics {
    fn default() -> Self {
        Self {
            ram_used_bytes: 0,
            ram_total_bytes: 1,
            swap_used_bytes: 0,
            swap_total_bytes: 0,
            swap_out_bps: 0,
            swap_out_mb_per_min: 0.0,
            sustained_thrash_secs: 0,
            severity: SwapSeverity::Normal,
            top_ai_culprit: None,
        }
    }
}

impl SwapMetrics {
    pub fn ram_pct(&self) -> f64 {
        if self.ram_total_bytes == 0 {
            return 0.0;
        }
        ((self.ram_used_bytes as f64 / self.ram_total_bytes as f64) * 100.0).clamp(0.0, 100.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmartSource {
    Win32NvmeIoctl,
    Smartctl,
    MacOsIoReg,
    LinuxSysfs,
    Simulated,
    Unavailable,
}

impl SmartSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Win32NvmeIoctl => "Win32 NVMe Direct (Zero-Admin)",
            Self::Smartctl => "smartmontools (smartctl)",
            Self::MacOsIoReg => "macOS IOKit / diskutil",
            Self::LinuxSysfs => "Linux Kernel sysfs",
            Self::Simulated => "Demo Simulator",
            Self::Unavailable => "Unavailable",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartHealth {
    pub drive_model: Option<String>,
    /// `100 - percentage_used.min(100)`
    pub health_pct: Option<u8>,
    pub percentage_used: Option<u8>,
    pub available_spare_pct: Option<u8>,
    pub temperature_c: Option<i16>,
    pub lifetime_tbw_bytes: Option<u128>,
    pub boot_written_bytes: Option<u64>,
    pub source: SmartSource,
}

impl Default for SmartHealth {
    fn default() -> Self {
        Self {
            drive_model: None,
            health_pct: None,
            percentage_used: None,
            available_spare_pct: None,
            temperature_c: None,
            lifetime_tbw_bytes: None,
            boot_written_bytes: None,
            source: SmartSource::Unavailable,
        }
    }
}

impl SmartHealth {
    /// Computes an `A+` .. `F` AI SSD Endurance Grade based on SMART wear, temperature, and live swap churn.
    pub fn endurance_grade(&self, swap: &SwapMetrics) -> (&'static str, &'static str) {
        let mut score: i32 = 100;

        if let Some(used) = self.percentage_used {
            score -= (used as i32) * 3 / 4;
            if used >= 90 {
                score -= 25;
            }
        }
        if let Some(temp) = self.temperature_c {
            if temp >= 75 {
                score -= 25;
            } else if temp >= 65 {
                score -= 10;
            }
        }
        match swap.severity {
            SwapSeverity::Thrashing => score -= 35,
            SwapSeverity::Elevated => score -= 15,
            SwapSeverity::Normal => {}
        }

        match score {
            92..=200 => (
                "A+",
                "Optimal AI SSD Endurance — Healthy NAND & Low Swap Churn",
            ),
            82..=91 => (
                "A",
                "Strong AI Readiness — Minor Wear, Safe Operating Envelope",
            ),
            70..=81 => (
                "B",
                "Moderate Pressure — Watch Local LLM RAM/Swap Allocation",
            ),
            55..=69 => ("C", "Elevated SSD Wear Risk — Active Swap or Aging NAND"),
            40..=54 => (
                "D",
                "High Wear Warning — Reduce Model Quantization or Enable Guard",
            ),
            _ => (
                "F",
                "Critical SSD Burn Risk — Severe Thrashing or Exhausted TBW",
            ),
        }
    }
}

/// Complete point-in-time system & process-tree telemetry snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemSnapshot {
    pub timestamp_epoch_ms: u64,
    pub elapsed_secs: f64,
    /// Physical storage write rate (bytes/sec), used to corroborate process I/O on Windows.
    pub physical_disk_write_bps: Option<u64>,
    pub session_total_written_bytes: u64,
    pub trees: Vec<LogicalTree>,
    pub swap: SwapMetrics,
    pub smart: SmartHealth,
}

/// Persisted record in `frozen_ledger.json` for crash-safe orphan recovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrozenEntry {
    pub root_pid: u32,
    pub root_start_time: u64,
    pub name: String,
    pub member_pids: Vec<(u32, u64)>,
    pub frozen_at_epoch_ms: u64,
    pub written_bytes_at_freeze: u64,
    pub reason: String,
}

/// Event emitted whenever the circuit breaker acts or warns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BreakerAction {
    Warned {
        root_pid: u32,
        name: String,
        reason: String,
    },
    Frozen {
        root_pid: u32,
        name: String,
        written_bytes: u64,
        budget_bytes: u64,
        prevented_hour_bytes: u64,
    },
    Resumed {
        root_pid: u32,
        name: String,
    },
    Killed {
        root_pid: u32,
        name: String,
    },
}

/// Summary receipt printed and optionally exported as Markdown after `ssdai run` or from TUI `[S]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WearReceipt {
    pub command_label: String,
    pub duration_secs: f64,
    pub child_written_bytes: u64,
    pub companion_daemon_name: Option<String>,
    pub companion_written_bytes: u64,
    pub peak_write_bps: u64,
    pub peak_swap_out_mb_per_min: f64,
    pub thrash_events: u32,
    pub was_frozen_or_stopped: bool,
    pub budget_bytes: u64,
    pub prevented_bytes_est: u64,
}

impl WearReceipt {
    pub fn total_attributed_bytes(&self) -> u64 {
        self.child_written_bytes
            .saturating_add(self.companion_written_bytes)
    }

    /// Extrapolates annualized Terabytes Written (TBW/year, decimal TB = 1e12 bytes) safely.
    /// Floors short runs at 1.0 second to avoid division-by-zero or absurd sub-millisecond spikes.
    pub fn annualized_tbw(&self) -> f64 {
        let effective_secs = self.duration_secs.max(1.0);
        let bytes_per_sec = (self.total_attributed_bytes() as f64) / effective_secs;
        let bytes_per_year = bytes_per_sec * 31_557_600.0; // 365.25 days
        bytes_per_year / 1_000_000_000_000.0
    }
}

/// Formats bytes into crisp human units (`10.02 GB`, `420.5 MB`, `512 KB`, `0 B`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if bytes == 0 {
        "0 B".to_string()
    } else if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}
