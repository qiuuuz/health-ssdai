use ratatui::widgets::TableState;

use crate::model::{
    format_bytes, BreakerAction, GuardMode, LogicalTree, ProcessTag, SwapSeverity, SystemSnapshot,
    TreeStatus,
};
use crate::tui::theme::ThemeKind;

const MAX_SPARKLINE_POINTS: usize = 72;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveModal {
    ConfirmKill { root_pid: u32, name: String },
    Help,
}

pub struct TuiApp {
    pub guard_mode: GuardMode,
    pub theme: ThemeKind,
    pub privacy_mode: bool,
    pub ai_only_filter: bool,
    pub demo_mode: bool,
    pub snapshot: Option<SystemSnapshot>,
    pub disk_history: Vec<u64>,
    pub swap_history: Vec<u64>,
    pub peak_disk_write_bps: u64,
    pub peak_swap_mb_per_min: f64,
    pub thrash_events: u32,
    pub table_state: TableState,
    pub status_message: String,
    pub modal: Option<ActiveModal>,
    pub should_quit: bool,
    pub breaker_events_count: usize,
    pub estimated_saved_bytes: u64,
}

impl TuiApp {
    pub fn new(
        guard_mode: GuardMode,
        theme: ThemeKind,
        privacy_mode: bool,
        demo_mode: bool,
    ) -> Self {
        let mut table_state = TableState::default();
        table_state.select(Some(0));

        let status_message = if demo_mode {
            "Demo simulator active (0 B written to real SSD) — press ? for shortcuts.".to_string()
        } else {
            "Monitoring live SSD write budgets — press ? for keyboard shortcuts.".to_string()
        };

        Self {
            guard_mode,
            theme,
            privacy_mode,
            ai_only_filter: false,
            demo_mode,
            snapshot: None,
            disk_history: Vec::with_capacity(MAX_SPARKLINE_POINTS),
            swap_history: Vec::with_capacity(MAX_SPARKLINE_POINTS),
            peak_disk_write_bps: 0,
            peak_swap_mb_per_min: 0.0,
            thrash_events: 0,
            table_state,
            status_message,
            modal: None,
            should_quit: false,
            breaker_events_count: 0,
            estimated_saved_bytes: 0,
        }
    }

    pub fn visible_trees(&self) -> Vec<&LogicalTree> {
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };

        snapshot
            .trees
            .iter()
            .filter(|tree| {
                !self.ai_only_filter
                    || tree.tag == ProcessTag::Ai
                    || tree.status == TreeStatus::Frozen
            })
            .collect()
    }

    pub fn selected_tree(&self) -> Option<&LogicalTree> {
        let idx = self.table_state.selected()?;
        self.visible_trees().into_iter().nth(idx)
    }

    pub fn select_next(&mut self) {
        let len = self.visible_trees().len();
        if len == 0 {
            self.table_state.select(None);
            return;
        }
        let next = match self.table_state.selected() {
            Some(i) if i + 1 < len => i + 1,
            _ => 0,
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

    pub fn ingest_tick(&mut self, snapshot: SystemSnapshot, actions: Vec<BreakerAction>) {
        let disk_bps = snapshot
            .physical_disk_write_bps
            .unwrap_or_else(|| snapshot.trees.iter().map(|t| t.write_bps).sum());

        if disk_bps > self.peak_disk_write_bps {
            self.peak_disk_write_bps = disk_bps;
        }

        let disk_point = if disk_bps == 0 {
            0
        } else {
            (disk_bps / 1024).max(1)
        };
        push_capped(&mut self.disk_history, disk_point, MAX_SPARKLINE_POINTS);

        if snapshot.swap.swap_out_mb_per_min > self.peak_swap_mb_per_min {
            self.peak_swap_mb_per_min = snapshot.swap.swap_out_mb_per_min;
        }
        if snapshot.swap.severity == SwapSeverity::Thrashing {
            self.thrash_events = self.thrash_events.saturating_add(1);
        }

        let swap_point = (snapshot.swap.swap_out_mb_per_min * 10.0).round().max(0.0) as u64;
        push_capped(&mut self.swap_history, swap_point, MAX_SPARKLINE_POINTS);

        for act in actions {
            self.breaker_events_count = self.breaker_events_count.saturating_add(1);
            match act {
                BreakerAction::Frozen {
                    root_pid,
                    name,
                    written_bytes,
                    prevented_hour_bytes,
                    ..
                } => {
                    self.estimated_saved_bytes = self
                        .estimated_saved_bytes
                        .saturating_add(prevented_hour_bytes);
                    self.status_message = format!(
                        "❄ Circuit breaker froze {name} (PID {root_pid}) at {} · est. {}/hr saved",
                        format_bytes(written_bytes),
                        format_bytes(prevented_hour_bytes)
                    );
                }
                BreakerAction::Warned {
                    root_pid,
                    name,
                    reason,
                } => {
                    self.status_message = format!("▲ Warning: {name} (PID {root_pid}) {reason}");
                }
                BreakerAction::Resumed { root_pid, name } => {
                    self.status_message = format!("▸ Resumed {name} (PID {root_pid})");
                }
                BreakerAction::Killed { root_pid, name } => {
                    self.status_message = format!("✕ Terminated {name} (PID {root_pid})");
                }
            }
        }

        self.snapshot = Some(snapshot);

        let len = self.visible_trees().len();
        if len == 0 {
            self.table_state.select(None);
        } else {
            let clamped = self
                .table_state
                .selected()
                .map(|i| i.min(len - 1))
                .unwrap_or(0);
            self.table_state.select(Some(clamped));
        }
    }
}

fn push_capped(buf: &mut Vec<u64>, value: u64, cap: usize) {
    if buf.len() >= cap {
        buf.remove(0);
    }
    buf.push(value);
}

/// Redacts local user home paths and sensitive credentials/tokens from command strings
/// when Privacy Mode is enabled or when exporting shareable wear receipts.
pub fn redact_sensitive_command(input: &str) -> String {
    let mut out = Vec::new();
    let mut redact_next = false;

    for token in input.split_whitespace() {
        if redact_next {
            out.push(replace_preserving_quotes(token, "[REDACTED]"));
            redact_next = false;
            continue;
        }

        let lower = token.to_ascii_lowercase();
        if matches!(lower.as_str(), "--api-key" | "--token" | "--secret") {
            out.push(token.to_string());
            redact_next = true;
            continue;
        }

        if let Some((lhs, rhs)) = token.split_once('=') {
            let lhs_lower = lhs.to_ascii_lowercase();
            let is_sensitive_flag =
                matches!(lhs_lower.as_str(), "--api-key" | "--token" | "--secret")
                    || lhs_lower.contains("api_key")
                    || lhs_lower.contains("token")
                    || lhs_lower.contains("secret");

            if is_sensitive_flag || has_secret_prefix(strip_quotes(rhs)) {
                out.push(format!(
                    "{lhs}={}",
                    replace_preserving_quotes(rhs, "[REDACTED]")
                ));
                continue;
            }

            out.push(format!("{lhs}={}", redact_user_paths(rhs)));
            continue;
        }

        if has_secret_prefix(strip_quotes(token)) {
            out.push(replace_preserving_quotes(token, "[REDACTED]"));
            continue;
        }

        out.push(redact_user_paths(token));
    }

    out.join(" ")
}

fn has_secret_prefix(value: &str) -> bool {
    value.starts_with("sk-")
        || value.starts_with("ghp_")
        || value.starts_with("hf_")
        || value.starts_with("AIza")
}

fn strip_quotes(s: &str) -> &str {
    s.trim_matches(|c| c == '"' || c == '\'')
}

fn replace_preserving_quotes(token: &str, replacement: &str) -> String {
    if token.len() >= 2
        && ((token.starts_with('"') && token.ends_with('"'))
            || (token.starts_with('\'') && token.ends_with('\'')))
    {
        let q = &token[..1];
        format!("{q}{replacement}{q}")
    } else {
        replacement.to_string()
    }
}

fn redact_user_paths(token: &str) -> String {
    let mut current = token.to_string();
    current = redact_path_segment(&current, "\\users\\", '\\');
    current = redact_path_segment(&current, "/users/", '/');
    current = redact_path_segment(&current, "/home/", '/');
    current
}

fn redact_path_segment(input: &str, marker_lower: &str, sep: char) -> String {
    let lower = input.to_ascii_lowercase();
    let Some(idx) = lower.find(marker_lower) else {
        return input.to_string();
    };

    let prefix_end = idx + marker_lower.len();
    let prefix = &input[..prefix_end];
    let rest = &input[prefix_end..];

    if rest.is_empty() {
        return input.to_string();
    }

    let user_end = rest.find([sep, '/', '\\', '"', '\'']).unwrap_or(rest.len());

    if user_end == 0 {
        return input.to_string();
    }

    let suffix = &rest[user_end..];
    format!("{prefix}***{suffix}")
}
