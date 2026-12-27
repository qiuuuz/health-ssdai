use ratatui::widgets::TableState;

use crate::model::{
    format_bytes, BreakerAction, GuardMode, LogicalTree, ProcessTag, SmartHealth, SwapMetrics,
    SystemSnapshot, TreeStatus, WearReceipt,
};
use crate::tui::receipt::render_wear_receipt_markdown;
use crate::tui::theme::ThemeKind;

const SPARKLINE_CAP: usize = 60;

#[derive(Debug, Clone)]
pub enum ActiveModal {
    ConfirmKill { root_pid: u32, name: String },
    ShareReceipt { markdown: String },
}

pub struct TuiApp {
    pub theme: ThemeKind,
    pub mode: GuardMode,
    pub is_demo: bool,
    pub privacy_mode: bool,
    pub ai_only_filter: bool,
    pub snapshot: SystemSnapshot,
    pub table_state: TableState,
    pub write_history_mb_s: Vec<u64>,
    pub swap_history_mb_m: Vec<u64>,
    pub status_banner: String,
    pub modal: Option<ActiveModal>,
    pub peak_write_bps: u64,
    pub peak_swap_mb_m: f64,
    pub thrash_events: u32,
    pub prevented_bytes_est: u64,
    pub should_quit: bool,
}

impl TuiApp {
    pub fn new(theme: ThemeKind, mode: GuardMode, is_demo: bool) -> Self {
        let mut table_state = TableState::default();
        table_state.select(Some(0));
        Self {
            theme,
            mode,
            is_demo,
            privacy_mode: false,
            ai_only_filter: false,
            snapshot: SystemSnapshot {
                timestamp_epoch_ms: 0,
                elapsed_secs: 0.0,
                physical_disk_write_bps: None,
                session_total_written_bytes: 0,
                trees: Vec::new(),
                swap: SwapMetrics::default(),
                smart: SmartHealth::default(),
            },
            table_state,
            write_history_mb_s: vec![0; 24],
            swap_history_mb_m: vec![0; 24],
            status_banner: if is_demo {
                "DEMO SIMULATOR ACTIVE (0 bytes written to real SSD) — watch runaway AI auto-freeze!"
                    .to_string()
            } else {
                "Monitoring live SSD write budgets & RAM->Swap pressure. Press [T] Theme, [X] Privacy, [S] Share."
                    .to_string()
            },
            modal: None,
            peak_write_bps: 0,
            peak_swap_mb_m: 0.0,
            thrash_events: 0,
            prevented_bytes_est: 0,
            should_quit: false,
        }
    }

    pub fn visible_trees(&self) -> Vec<&LogicalTree> {
        self.snapshot
            .trees
            .iter()
            .filter(|t| {
                if self.ai_only_filter {
                    t.tag == ProcessTag::Ai || t.status == TreeStatus::Frozen
                } else {
                    true
                }
            })
            .collect()
    }

    pub fn selected_tree(&self) -> Option<LogicalTree> {
        let visible = self.visible_trees();
        let idx = self.table_state.selected()?;
        visible.get(idx).map(|t| (*t).clone())
    }

    pub fn select_next(&mut self) {
        let len = self.visible_trees().len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let next = match self.table_state.selected() {
            Some(i) => (i + 1) % len,
            None => 0,
        };
        self.table_state.select(Some(next));
    }

    pub fn select_prev(&mut self) {
        let len = self.visible_trees().len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let prev = match self.table_state.selected() {
            Some(0) | None => len - 1,
            Some(i) => i - 1,
        };
        self.table_state.select(Some(prev));
    }

    pub fn ingest_tick(&mut self, snap: SystemSnapshot, actions: Vec<BreakerAction>) {
        let total_bps: u64 = snap
            .trees
            .iter()
            .fold(0u64, |acc, t| acc.saturating_add(t.write_bps));
        if total_bps > self.peak_write_bps {
            self.peak_write_bps = total_bps;
        }
        if snap.swap.swap_out_mb_per_min > self.peak_swap_mb_m {
            self.peak_swap_mb_m = snap.swap.swap_out_mb_per_min;
        }
        if snap.swap.severity == crate::model::SwapSeverity::Thrashing {
            self.thrash_events = self.thrash_events.saturating_add(1);
        }

        let mb_s = total_bps / (1024 * 1024);
        self.write_history_mb_s.push(mb_s);
        if self.write_history_mb_s.len() > SPARKLINE_CAP {
            self.write_history_mb_s.remove(0);
        }

        let swap_mb_m = snap.swap.swap_out_mb_per_min.round().max(0.0) as u64;
        self.swap_history_mb_m.push(swap_mb_m);
        if self.swap_history_mb_m.len() > SPARKLINE_CAP {
            self.swap_history_mb_m.remove(0);
        }

        for act in actions {
            match act {
                BreakerAction::Frozen {
                    root_pid,
                    name,
                    written_bytes,
                    prevented_hour_bytes,
                    ..
                } => {
                    self.prevented_bytes_est = self
                        .prevented_bytes_est
                        .saturating_add(prevented_hour_bytes);
                    self.status_banner = format!(
                        "❄ CIRCUIT BREAKER TRIPPED: Frozen {} (PID {}) at {} — est. {} SSD wear prevented/hr!",
                        name,
                        root_pid,
                        format_bytes(written_bytes),
                        format_bytes(prevented_hour_bytes)
                    );
                }
                BreakerAction::Warned {
                    root_pid,
                    name,
                    reason,
                } => {
                    self.status_banner =
                        format!("▲ WARNING: {} (PID {}) {}", name, root_pid, reason);
                }
                BreakerAction::Resumed { root_pid, name } => {
                    self.status_banner = format!("▶ RESUMED: {} (PID {})", name, root_pid);
                }
                BreakerAction::Killed { root_pid, name } => {
                    self.status_banner = format!("✕ TERMINATED: {} (PID {})", name, root_pid);
                }
            }
        }

        self.snapshot = snap;
        let len = self.visible_trees().len();
        if len == 0 {
            self.table_state.select(None);
        } else if let Some(idx) = self.table_state.selected() {
            if idx >= len {
                self.table_state.select(Some(len - 1));
            }
        } else {
            self.table_state.select(Some(0));
        }
    }

    pub fn build_share_markdown(&self) -> String {
        let has_frozen = self
            .snapshot
            .trees
            .iter()
            .any(|t| t.status == TreeStatus::Frozen);
        let receipt = WearReceipt {
            command_label: if self.is_demo {
                "ssdai top --demo (Simulated AI Session)".to_string()
            } else {
                "ssdai top (Live Guard Session)".to_string()
            },
            duration_secs: self.snapshot.elapsed_secs.max(1.0),
            child_written_bytes: self.snapshot.session_total_written_bytes,
            companion_daemon_name: None,
            companion_written_bytes: 0,
            peak_write_bps: self.peak_write_bps,
            peak_swap_out_mb_per_min: self.peak_swap_mb_m,
            thrash_events: self.thrash_events,
            was_frozen_or_stopped: has_frozen,
            budget_bytes: 10 * 1024 * 1024 * 1024,
            prevented_bytes_est: self.prevented_bytes_est,
        };
        render_wear_receipt_markdown(&receipt)
    }
}

/// `[X]` Streamer / Privacy Mode redactor:
/// Masks home-directory usernames (`C:\Users\name\...`, `/Users/name/...`, `/home/name/...`)
/// and secret API keys/tokens (`--api-key`, `--token`, `--secret`, `sk-...`, `ghp_...`, `hf_...`)
/// while preserving readable executable & script names for clean social screenshots.
pub fn redact_sensitive_command(input: &str) -> String {
    let mut tokens: Vec<String> = Vec::new();
    let mut redact_next = false;

    for raw in input.split_whitespace() {
        if redact_next {
            tokens.push("[REDACTED]".to_string());
            redact_next = false;
            continue;
        }

        let lower = raw.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "--api-key" | "--apikey" | "--token" | "--secret" | "--password" | "-k"
        ) {
            tokens.push(raw.to_string());
            redact_next = true;
            continue;
        }

        if let Some((flag, _val)) = raw.split_once('=') {
            let fl = flag.to_ascii_lowercase();
            if fl.contains("key")
                || fl.contains("token")
                || fl.contains("secret")
                || fl.contains("pass")
            {
                tokens.push(format!("{}=[REDACTED]", flag));
                continue;
            }
        }

        if raw.starts_with("sk-")
            || raw.starts_with("ghp_")
            || raw.starts_with("hf_")
            || raw.starts_with("AIza")
        {
            tokens.push("[REDACTED]".to_string());
            continue;
        }

        tokens.push(redact_home_path(raw));
    }

    tokens.join(" ")
}

fn redact_home_path(token: &str) -> String {
    // Windows: C:\Users\<user>\...
    let lower = token.to_ascii_lowercase();
    if let Some(pos) = lower.find("\\users\\") {
        let prefix_end = pos + "\\users\\".len();
        if let Some(rest_slash) = token[prefix_end..].find('\\') {
            return format!(
                "{}***{}",
                &token[..prefix_end],
                &token[prefix_end + rest_slash..]
            );
        }
        return format!("{}***", &token[..prefix_end]);
    }

    // macOS / Linux: /Users/<user>/... or /home/<user>/...
    for marker in ["/Users/", "/home/"] {
        if let Some(pos) = token.find(marker) {
            let prefix_end = pos + marker.len();
            if let Some(rest_slash) = token[prefix_end..].find('/') {
                return format!(
                    "{}***{}",
                    &token[..prefix_end],
                    &token[prefix_end + rest_slash..]
                );
            }
            return format!("{}***", &token[..prefix_end]);
        }
    }

    token.to_string()
}
