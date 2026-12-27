#[cfg(unix)]
pub mod control_unix;
#[cfg(windows)]
pub mod control_win;
pub mod ledger;
pub mod notify;
pub mod safety;

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::breaker::ledger::FreezeLedger;
use crate::breaker::notify::{AlertSink, OsNotifier};
use crate::breaker::safety::SafetyGuard;
use crate::config::AppConfig;
use crate::model::{
    BreakerAction, FrozenEntry, GuardMode, LogicalTree, ProcessTag, SwapSeverity, SystemSnapshot,
    TreeStatus,
};

/// Abstraction over OS process suspend/resume/kill so circuit-breaker logic is 100% testable
/// without ever freezing real processes during `cargo test`.
pub trait ProcessController: Send {
    fn suspend_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String>;
    fn resume_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String>;
    fn kill_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String>;
    fn is_pid_alive(&self, pid: u32, expected_start_time: u64) -> bool;
}

/// Real cross-platform OS process controller (`NtSuspendProcess` on Windows, `SIGSTOP` on Unix).
#[derive(Debug, Default)]
pub struct OsProcessController;

impl ProcessController for OsProcessController {
    fn suspend_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String> {
        #[cfg(windows)]
        {
            control_win::suspend_pid(pid, expected_start_time)
        }
        #[cfg(unix)]
        {
            control_unix::suspend_pid(pid, expected_start_time)
        }
    }

    fn resume_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String> {
        #[cfg(windows)]
        {
            control_win::resume_pid(pid, expected_start_time)
        }
        #[cfg(unix)]
        {
            control_unix::resume_pid(pid, expected_start_time)
        }
    }

    fn kill_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String> {
        #[cfg(windows)]
        {
            control_win::kill_pid(pid, expected_start_time)
        }
        #[cfg(unix)]
        {
            control_unix::kill_pid(pid, expected_start_time)
        }
    }

    fn is_pid_alive(&self, pid: u32, expected_start_time: u64) -> bool {
        #[cfg(windows)]
        {
            control_win::is_pid_alive(pid, expected_start_time)
        }
        #[cfg(unix)]
        {
            control_unix::is_pid_alive(pid, expected_start_time)
        }
    }
}

/// Windows IPC pipe false-positive guard:
/// On Windows (`GetProcessIoCounters`), stdio/named-pipe streaming shows up as process writes.
/// When physical volume write rate is known, require at least 5 MiB/s or >= 25% physical writes
/// before auto-freezing so pure JSON/token pipe streaming never trips the SSD circuit breaker.
pub fn passes_physical_io_corroboration(
    tree_write_bps: u64,
    physical_disk_write_bps: Option<u64>,
    enforce_ipc_guard: bool,
) -> bool {
    if !enforce_ipc_guard {
        return true;
    }
    let Some(phys_bps) = physical_disk_write_bps else {
        return true;
    };
    if tree_write_bps == 0 {
        return true;
    }
    const MIN_PHYS_BPS: u64 = 5 * 1024 * 1024; // 5 MiB/s
    phys_bps >= MIN_PHYS_BPS || phys_bps.saturating_mul(4) >= tree_write_bps
}

pub struct CircuitBreaker {
    cfg: AppConfig,
    safety: SafetyGuard,
    ledger: FreezeLedger,
    controller: Box<dyn ProcessController>,
    notifier: Box<dyn AlertSink>,
    warned_roots: HashSet<u32>,
    suspended_pids: HashSet<(u32, u64)>,
    enforce_ipc_guard: bool,
}

impl CircuitBreaker {
    pub fn new_live(cfg: AppConfig, ancestor_pids: HashSet<u32>) -> Self {
        let mut breaker = Self::with_backends(
            cfg,
            SafetyGuard::for_current_process(ancestor_pids),
            FreezeLedger::load_default(),
            Box::new(OsProcessController),
            Box::new(OsNotifier::new_default()),
            cfg!(windows),
        );
        breaker.prune_dead_orphans();
        breaker
    }

    pub fn with_backends(
        cfg: AppConfig,
        safety: SafetyGuard,
        ledger: FreezeLedger,
        controller: Box<dyn ProcessController>,
        notifier: Box<dyn AlertSink>,
        enforce_ipc_guard: bool,
    ) -> Self {
        let mut suspended_pids = HashSet::new();
        for entry in ledger.entries() {
            for &member in &entry.member_pids {
                suspended_pids.insert(member);
            }
        }
        Self {
            cfg,
            safety,
            ledger,
            controller,
            notifier,
            warned_roots: HashSet::new(),
            suspended_pids,
            enforce_ipc_guard,
        }
    }

    pub fn frozen_root_pids(&self) -> HashSet<u32> {
        self.ledger.frozen_root_pids()
    }

    pub fn orphan_entries(&self) -> &[FrozenEntry] {
        self.ledger.entries()
    }

    pub fn prune_dead_orphans(&mut self) {
        let ctrl = &self.controller;
        self.ledger
            .retain(|e| ctrl.is_pid_alive(e.root_pid, e.root_start_time));
        let alive_set: HashSet<(u32, u64)> = self
            .ledger
            .entries()
            .iter()
            .flat_map(|e| e.member_pids.iter().copied())
            .collect();
        self.suspended_pids = alive_set;
    }

    pub fn evaluate_snapshot(
        &mut self,
        snap: &mut SystemSnapshot,
        mode: GuardMode,
        freeze_on_thrash: bool,
    ) -> Vec<BreakerAction> {
        let mut actions = Vec::new();
        let frozen_roots = self.frozen_root_pids();
        let phys_bps = snap.physical_disk_write_bps;

        for tree in &mut snap.trees {
            if frozen_roots.contains(&tree.root_pid) {
                tree.status = TreeStatus::Frozen;
                continue;
            }

            if tree.budget_bytes == 0 {
                continue;
            }

            let ratio = tree.budget_ratio();
            if ratio >= self.cfg.warn_ratio && self.warned_roots.insert(tree.root_pid) {
                let warn = BreakerAction::Warned {
                    root_pid: tree.root_pid,
                    name: tree.name.clone(),
                    reason: format!("reached {:.0}% of SSD write budget", ratio * 100.0),
                };
                self.notifier.emit(&warn);
                actions.push(warn);
            }

            if tree.session_written_bytes >= tree.budget_bytes {
                let eligible_by_mode = match mode {
                    GuardMode::MonitorOnly => false,
                    GuardMode::ArmedAi => tree.tag == ProcessTag::Ai,
                    GuardMode::ArmedAll => tree.tag != ProcessTag::System,
                };

                let io_corroborated = passes_physical_io_corroboration(
                    tree.write_bps,
                    phys_bps,
                    self.enforce_ipc_guard,
                );

                if eligible_by_mode && !tree.is_ide_or_shell && io_corroborated {
                    if let Ok(act) =
                        self.freeze_tree_internal(tree, "SSD session write budget exceeded")
                    {
                        tree.status = TreeStatus::Frozen;
                        actions.push(act);
                    }
                } else {
                    tree.status = TreeStatus::ExceededWarn;
                }
            }
        }

        // Optional swap-thrashing auto-freeze (opt-in via `--freeze-on-thrash`).
        if freeze_on_thrash
            && mode != GuardMode::MonitorOnly
            && snap.swap.severity == SwapSeverity::Thrashing
            && snap.swap.sustained_thrash_secs >= 60
        {
            if let Some((culprit_pid, _, _)) = snap.swap.top_ai_culprit {
                if !self.frozen_root_pids().contains(&culprit_pid) {
                    if let Some(tree) = snap.trees.iter_mut().find(|t| t.root_pid == culprit_pid) {
                        if !tree.is_ide_or_shell {
                            if let Ok(act) = self.freeze_tree_internal(
                                tree,
                                "sustained RAM->Swap thrashing (>60s)",
                            ) {
                                tree.status = TreeStatus::Frozen;
                                actions.push(act);
                            }
                        }
                    }
                }
            }
        }

        actions
    }

    pub fn manual_freeze_tree(
        &mut self,
        tree: &LogicalTree,
        reason: &str,
    ) -> Result<BreakerAction, String> {
        self.freeze_tree_internal(tree, reason)
    }

    fn freeze_tree_internal(
        &mut self,
        tree: &LogicalTree,
        reason: &str,
    ) -> Result<BreakerAction, String> {
        self.safety.can_control(tree.root_pid, &tree.name)?;

        let members = if tree.member_pids.is_empty() {
            vec![(tree.root_pid, tree.root_start_time)]
        } else {
            tree.member_pids.clone()
        };

        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let entry = FrozenEntry {
            root_pid: tree.root_pid,
            root_start_time: tree.root_start_time,
            name: tree.name.clone(),
            member_pids: members.clone(),
            frozen_at_epoch_ms: now_ms,
            written_bytes_at_freeze: tree.session_written_bytes,
            reason: reason.to_string(),
        };

        // Write-ahead ledger persistence BEFORE suspending any OS process.
        let _ = self.ledger.record_freeze(entry);

        let mut suspended_any = false;
        let mut last_err = None;
        for (pid, start_time) in members {
            if self.safety.can_control(pid, &tree.name).is_err() {
                continue;
            }
            if !self.suspended_pids.insert((pid, start_time)) {
                // Already suspended — avoid incrementing Windows suspend count twice!
                suspended_any = true;
                continue;
            }
            match self.controller.suspend_pid(pid, start_time) {
                Ok(()) => suspended_any = true,
                Err(e) => {
                    self.suspended_pids.remove(&(pid, start_time));
                    last_err = Some(e);
                }
            }
        }

        if !suspended_any {
            self.ledger.remove_root(tree.root_pid);
            return Err(last_err.unwrap_or_else(|| {
                format!("failed to suspend any member of PID {}", tree.root_pid)
            }));
        }

        let action = BreakerAction::Frozen {
            root_pid: tree.root_pid,
            name: tree.name.clone(),
            written_bytes: tree.session_written_bytes,
            budget_bytes: tree.budget_bytes,
            prevented_hour_bytes: tree.write_bps.saturating_mul(3600),
        };
        self.notifier.emit(&action);
        Ok(action)
    }

    pub fn resume_tree(&mut self, root_pid: u32) -> Result<BreakerAction, String> {
        let Some(entry) = self.ledger.remove_root(root_pid) else {
            return Err(format!("PID {} is not in the frozen ledger", root_pid));
        };

        let mut resumed_any = false;
        let mut last_err = None;
        for (pid, start_time) in &entry.member_pids {
            self.suspended_pids.remove(&(*pid, *start_time));
            match self.controller.resume_pid(*pid, *start_time) {
                Ok(()) => resumed_any = true,
                Err(e) => last_err = Some(e),
            }
        }

        if !resumed_any {
            return Err(last_err.unwrap_or_else(|| {
                format!("no live members found to resume for PID {}", root_pid)
            }));
        }

        let action = BreakerAction::Resumed {
            root_pid: entry.root_pid,
            name: entry.name,
        };
        self.notifier.emit(&action);
        Ok(action)
    }

    pub fn resume_all(&mut self) -> Vec<Result<BreakerAction, String>> {
        let roots: Vec<u32> = self.ledger.entries().iter().map(|e| e.root_pid).collect();
        roots.into_iter().map(|pid| self.resume_tree(pid)).collect()
    }

    pub fn kill_tree(&mut self, tree: &LogicalTree) -> Result<BreakerAction, String> {
        self.safety.can_control(tree.root_pid, &tree.name)?;

        let members = if tree.member_pids.is_empty() {
            vec![(tree.root_pid, tree.root_start_time)]
        } else {
            tree.member_pids.clone()
        };

        let mut killed_any = false;
        let mut last_err = None;
        for (pid, start_time) in members {
            if self.safety.can_control(pid, &tree.name).is_err() {
                continue;
            }
            self.suspended_pids.remove(&(pid, start_time));
            match self.controller.kill_pid(pid, start_time) {
                Ok(()) => killed_any = true,
                Err(e) => last_err = Some(e),
            }
        }

        self.ledger.remove_root(tree.root_pid);

        if !killed_any {
            return Err(last_err.unwrap_or_else(|| {
                format!("failed to terminate any member of PID {}", tree.root_pid)
            }));
        }

        let action = BreakerAction::Killed {
            root_pid: tree.root_pid,
            name: tree.name.clone(),
        };
        self.notifier.emit(&action);
        Ok(action)
    }
}
