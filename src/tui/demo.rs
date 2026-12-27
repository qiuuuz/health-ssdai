use std::collections::HashSet;

use crate::model::{
    BreakerAction, GuardMode, LogicalTree, ProcessTag, SmartHealth, SmartSource, SwapMetrics,
    SwapSeverity, SystemSnapshot, TreeStatus,
};
use crate::tui::TuiBackend;

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

/// 100% in-memory, zero-disk-write AI workload & swap-thrashing simulator (`ssdai top --demo`).
/// Lets GitHub visitors experience runaway write spikes, swap thrashing, and automatic
/// `❄ FROZEN` circuit-breaking in 10 seconds with 0 bytes touched on their real SSD.
pub struct DemoSimulator {
    tick: u64,
    trees: Vec<LogicalTree>,
    frozen: HashSet<u32>,
    killed: HashSet<u32>,
}

impl Default for DemoSimulator {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoSimulator {
    pub fn new() -> Self {
        let trees = vec![
            LogicalTree {
                root_pid: 22910,
                root_start_time: 1001,
                name: "python.exe".to_string(),
                display_command:
                    "python C:\\Users\\dev\\ai-agents\\agent_loop.py --api-key sk-demo9921"
                        .to_string(),
                member_pids: vec![(22910, 1001), (22914, 1002), (22919, 1003)],
                child_count: 5,
                tag: ProcessTag::Ai,
                is_ide_or_shell: false,
                write_bps: 140 * MIB,
                session_written_bytes: 5 * GIB + 800 * MIB,
                budget_bytes: 10 * GIB,
                rss_bytes: 2 * GIB + 400 * MIB,
                status: TreeStatus::HighIo,
                unreadable_io: false,
            },
            LogicalTree {
                root_pid: 14820,
                root_start_time: 900,
                name: "ollama".to_string(),
                display_command: "ollama serve (llama3.3:70b-q4)".to_string(),
                member_pids: vec![(14820, 900), (14825, 901)],
                child_count: 2,
                tag: ProcessTag::Ai,
                is_ide_or_shell: false,
                write_bps: 85 * MIB,
                session_written_bytes: 3 * GIB + 200 * MIB,
                budget_bytes: 10 * GIB,
                rss_bytes: 9 * GIB + 600 * MIB,
                status: TreeStatus::Safe,
                unreadable_io: false,
            },
            LogicalTree {
                root_pid: 19402,
                root_start_time: 950,
                name: "claude".to_string(),
                display_command: "claude --autonomous-refactor /Users/alex/workspace/app"
                    .to_string(),
                member_pids: vec![(19402, 950)],
                child_count: 3,
                tag: ProcessTag::Ai,
                is_ide_or_shell: false,
                write_bps: 22 * MIB,
                session_written_bytes: GIB + 450 * MIB,
                budget_bytes: 10 * GIB,
                rss_bytes: 850 * MIB,
                status: TreeStatus::Safe,
                unreadable_io: false,
            },
            LogicalTree {
                root_pid: 8812,
                root_start_time: 500,
                name: "node".to_string(),
                display_command: "node vite dev --port 5173".to_string(),
                member_pids: vec![(8812, 500)],
                child_count: 1,
                tag: ProcessTag::Dev,
                is_ide_or_shell: false,
                write_bps: 2 * MIB,
                session_written_bytes: 120 * MIB,
                budget_bytes: 10 * GIB,
                rss_bytes: 420 * MIB,
                status: TreeStatus::Safe,
                unreadable_io: false,
            },
        ];

        Self {
            tick: 0,
            trees,
            frozen: HashSet::new(),
            killed: HashSet::new(),
        }
    }
}

impl TuiBackend for DemoSimulator {
    fn next_snapshot(&mut self, mode: GuardMode) -> (SystemSnapshot, Vec<BreakerAction>) {
        self.tick = self.tick.saturating_add(1);
        let mut actions = Vec::new();

        for tree in &mut self.trees {
            if self.killed.contains(&tree.root_pid) {
                tree.write_bps = 0;
                tree.status = TreeStatus::Killed;
                continue;
            }
            if self.frozen.contains(&tree.root_pid) {
                tree.write_bps = 0;
                tree.status = TreeStatus::Frozen;
                continue;
            }

            // Deterministic write progression per simulated workload.
            let step_bytes = match tree.root_pid {
                22910 => (520 + (self.tick % 4) * 60) * MIB, // Runaway agent spike -> hits 10GB around tick 8!
                14820 => (65 + (self.tick % 3) * 25) * MIB,
                19402 => (18 + (self.tick % 5) * 4) * MIB,
                _ => 2 * MIB,
            };

            tree.write_bps = step_bytes;
            tree.session_written_bytes = tree.session_written_bytes.saturating_add(step_bytes);

            if tree.session_written_bytes >= tree.budget_bytes {
                let can_auto_freeze = match mode {
                    GuardMode::MonitorOnly => false,
                    GuardMode::ArmedAi => tree.tag == ProcessTag::Ai,
                    GuardMode::ArmedAll => tree.tag != ProcessTag::System,
                };
                if can_auto_freeze {
                    self.frozen.insert(tree.root_pid);
                    tree.status = TreeStatus::Frozen;
                    let prevented = tree.write_bps.saturating_mul(3600);
                    tree.write_bps = 0;
                    actions.push(BreakerAction::Frozen {
                        root_pid: tree.root_pid,
                        name: tree.name.clone(),
                        written_bytes: tree.session_written_bytes,
                        budget_bytes: tree.budget_bytes,
                        prevented_hour_bytes: prevented,
                    });
                } else {
                    tree.status = TreeStatus::ExceededWarn;
                }
            } else if tree.budget_ratio() >= 0.75 || tree.write_bps >= 50 * MIB {
                tree.status = TreeStatus::HighIo;
            } else {
                tree.status = TreeStatus::Safe;
            }
        }

        // Simulate a dramatic Swap Thrashing wave on ticks 4..12 while ollama is unfrozen.
        let ollama_active = !self.frozen.contains(&14820) && !self.killed.contains(&14820);
        let thrash_wave = ollama_active && (4..=12).contains(&(self.tick % 18));
        let swap_mb_m = if thrash_wave {
            420.0 + ((self.tick % 5) as f64) * 35.0
        } else if ollama_active {
            64.0
        } else {
            8.0
        };

        let swap = SwapMetrics {
            ram_used_bytes: if thrash_wave {
                14 * GIB + 600 * MIB
            } else {
                11 * GIB + 400 * MIB
            },
            ram_total_bytes: 16 * GIB,
            swap_used_bytes: if thrash_wave { 9 * GIB } else { 3 * GIB },
            swap_total_bytes: 16 * GIB,
            swap_out_bps: ((swap_mb_m * 1024.0 * 1024.0) / 60.0) as u64,
            swap_out_mb_per_min: swap_mb_m,
            sustained_thrash_secs: if thrash_wave { self.tick } else { 0 },
            severity: if thrash_wave {
                SwapSeverity::Thrashing
            } else if swap_mb_m > 50.0 {
                SwapSeverity::Elevated
            } else {
                SwapSeverity::Normal
            },
            top_ai_culprit: Some((14820, "ollama".to_string(), 9 * GIB + 600 * MIB)),
        };

        let session_total = self
            .trees
            .iter()
            .fold(0u64, |acc, t| acc.saturating_add(t.session_written_bytes));

        let snap = SystemSnapshot {
            timestamp_epoch_ms: self.tick * 1000,
            elapsed_secs: self.tick as f64,
            physical_disk_write_bps: Some(
                self.trees
                    .iter()
                    .fold(0u64, |acc, t| acc.saturating_add(t.write_bps)),
            ),
            session_total_written_bytes: session_total,
            trees: self.trees.clone(),
            swap,
            smart: SmartHealth {
                drive_model: Some("Samsung SSD 990 PRO 1TB (Simulated)".to_string()),
                health_pct: Some(96),
                percentage_used: Some(4),
                available_spare_pct: Some(100),
                temperature_c: Some(if thrash_wave { 54 } else { 41 }),
                lifetime_tbw_bytes: Some(14_200_000_000_000),
                boot_written_bytes: Some(191 * GIB),
                source: SmartSource::Simulated,
            },
        };

        (snap, actions)
    }

    fn freeze_tree(&mut self, tree: &LogicalTree) -> Result<String, String> {
        self.frozen.insert(tree.root_pid);
        Ok(format!(
            "❄ [DEMO] Frozen {} (PID {})",
            tree.name, tree.root_pid
        ))
    }

    fn resume_tree(&mut self, root_pid: u32) -> Result<String, String> {
        if self.frozen.remove(&root_pid) {
            if let Some(t) = self.trees.iter_mut().find(|t| t.root_pid == root_pid) {
                t.budget_bytes = t.budget_bytes.saturating_add(5 * GIB);
                t.status = TreeStatus::Safe;
            }
            Ok(format!("▶ [DEMO] Resumed PID {} (+5 GiB budget)", root_pid))
        } else {
            Err(format!("PID {} is not frozen", root_pid))
        }
    }

    fn kill_tree(&mut self, tree: &LogicalTree) -> Result<String, String> {
        self.frozen.remove(&tree.root_pid);
        self.killed.insert(tree.root_pid);
        Ok(format!(
            "✕ [DEMO] Terminated {} (PID {})",
            tree.name, tree.root_pid
        ))
    }

    fn bump_budget(&mut self, root_pid: u32, add_bytes: u64) {
        if let Some(t) = self.trees.iter_mut().find(|t| t.root_pid == root_pid) {
            t.budget_bytes = t.budget_bytes.saturating_add(add_bytes);
        }
    }
}
