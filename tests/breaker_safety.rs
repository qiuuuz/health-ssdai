use std::collections::{HashMap, HashSet};

use ssdai::breaker::ledger::FreezeLedger;
use ssdai::breaker::notify::SilentNotifier;
use ssdai::breaker::safety::SafetyGuard;
use ssdai::breaker::{passes_physical_io_corroboration, CircuitBreaker, ProcessController};
use ssdai::config::AppConfig;
use ssdai::model::{
    GuardMode, LogicalTree, ProcessTag, SmartHealth, SwapMetrics, SystemSnapshot, TreeStatus,
};

struct MockController {
    live_start_times: HashMap<u32, u64>,
    suspend_calls: Vec<(u32, u64)>,
    resume_calls: Vec<(u32, u64)>,
    kill_calls: Vec<(u32, u64)>,
}

impl MockController {
    fn new(procs: &[(u32, u64)]) -> Self {
        Self {
            live_start_times: procs.iter().copied().collect(),
            suspend_calls: Vec::new(),
            resume_calls: Vec::new(),
            kill_calls: Vec::new(),
        }
    }
}

impl ProcessController for MockController {
    fn suspend_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String> {
        match self.live_start_times.get(&pid) {
            Some(&actual) if actual == expected_start_time => {
                self.suspend_calls.push((pid, expected_start_time));
                Ok(())
            }
            _ => Err(format!("PID {} mismatch or dead", pid)),
        }
    }

    fn resume_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String> {
        match self.live_start_times.get(&pid) {
            Some(&actual) if actual == expected_start_time => {
                self.resume_calls.push((pid, expected_start_time));
                Ok(())
            }
            _ => Err(format!("PID {} recycled or dead", pid)),
        }
    }

    fn kill_pid(&mut self, pid: u32, expected_start_time: u64) -> Result<(), String> {
        match self.live_start_times.get(&pid) {
            Some(&actual) if actual == expected_start_time => {
                self.kill_calls.push((pid, expected_start_time));
                Ok(())
            }
            _ => Err(format!("PID {} recycled or dead", pid)),
        }
    }

    fn is_pid_alive(&self, pid: u32, expected_start_time: u64) -> bool {
        self.live_start_times.get(&pid) == Some(&expected_start_time)
    }
}

fn make_tree(
    pid: u32,
    start_time: u64,
    name: &str,
    tag: ProcessTag,
    written: u64,
    write_bps: u64,
    budget: u64,
) -> LogicalTree {
    LogicalTree {
        root_pid: pid,
        root_start_time: start_time,
        name: name.to_string(),
        display_command: name.to_string(),
        member_pids: vec![(pid, start_time)],
        child_count: 0,
        tag,
        is_ide_or_shell: false,
        write_bps,
        session_written_bytes: written,
        budget_bytes: budget,
        rss_bytes: 500_000_000,
        status: TreeStatus::Safe,
        unreadable_io: false,
    }
}

#[test]
fn safety_guard_blocks_system_self_and_ancestor_pids() {
    let mut ancestors = HashSet::new();
    ancestors.insert(9001);
    let guard = SafetyGuard::new(4242, ancestors);

    assert!(guard.can_control(0, "System").is_err());
    assert!(guard.can_control(1, "systemd").is_err());
    assert!(guard.can_control(4, "System").is_err());
    assert!(guard.can_control(4242, "ssdai.exe").is_err());
    assert!(guard.can_control(9001, "WindowsTerminal.exe").is_err());
    assert!(guard.can_control(1234, "explorer.exe").is_err());
    assert!(guard.can_control(1234, "sshd").is_err());
    assert!(guard.can_control(22910, "python.exe").is_ok());
}

#[test]
fn windows_ipc_pipe_guard_prevents_false_freeze_when_physical_disk_idle() {
    let hundred_mb_s = 100 * 1024 * 1024;
    // Pure JSON stdio streaming: 100 MB/s reported by process, 0 B/s on physical NVMe!
    assert!(!passes_physical_io_corroboration(
        hundred_mb_s,
        Some(0),
        true
    ));
    // Real disk write: 80 MB/s physical NVMe matches 100 MB/s process write.
    assert!(passes_physical_io_corroboration(
        hundred_mb_s,
        Some(80 * 1024 * 1024),
        true
    ));
    // Non-Windows or unavailable physical counter falls back to allowing breaker.
    assert!(passes_physical_io_corroboration(
        hundred_mb_s,
        Some(0),
        false
    ));
    assert!(passes_physical_io_corroboration(hundred_mb_s, None, true));
}

#[test]
fn armed_ai_freezes_only_ai_and_pid_reuse_is_rejected_on_resume() {
    let ledger_path =
        std::env::temp_dir().join(format!("ssdai-test-ledger-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&ledger_path);

    let cfg = AppConfig::default();
    let budget = 10 * 1024 * 1024 * 1024;
    let ctrl = MockController::new(&[(2000, 1000), (3000, 1000)]);

    let mut breaker = CircuitBreaker::with_backends(
        cfg,
        SafetyGuard::new(9999, HashSet::new()),
        FreezeLedger::load_from(ledger_path.clone()),
        Box::new(ctrl),
        Box::new(SilentNotifier),
        true,
    );

    let mut snap = SystemSnapshot {
        timestamp_epoch_ms: 1,
        elapsed_secs: 5.0,
        physical_disk_write_bps: Some(150 * 1024 * 1024),
        session_total_written_bytes: 22 * 1024 * 1024 * 1024,
        trees: vec![
            make_tree(
                2000,
                1000,
                "python.exe",
                ProcessTag::Ai,
                11 * 1024 * 1024 * 1024,
                200 * 1024 * 1024,
                budget,
            ),
            make_tree(
                3000,
                1000,
                "cargo.exe",
                ProcessTag::Dev,
                11 * 1024 * 1024 * 1024,
                200 * 1024 * 1024,
                budget,
            ),
        ],
        swap: SwapMetrics::default(),
        smart: SmartHealth::default(),
    };

    let actions = breaker.evaluate_snapshot(&mut snap, GuardMode::ArmedAi, false);
    assert!(actions.iter().any(|a| matches!(
        a,
        ssdai::model::BreakerAction::Frozen { root_pid: 2000, .. }
    )));
    assert_eq!(snap.trees[0].status, TreeStatus::Frozen);
    assert_eq!(snap.trees[1].status, TreeStatus::ExceededWarn);

    // Reload ledger in a fresh CircuitBreaker where PID 2000 was recycled with start_time 9999!
    let recycled_ctrl = MockController::new(&[(2000, 9999)]);
    let mut recovered = CircuitBreaker::with_backends(
        AppConfig::default(),
        SafetyGuard::new(9999, HashSet::new()),
        FreezeLedger::load_from(ledger_path.clone()),
        Box::new(recycled_ctrl),
        Box::new(SilentNotifier),
        true,
    );

    // Must refuse to send resume to recycled PID 2000!
    assert!(recovered.resume_tree(2000).is_err());
    let _ = std::fs::remove_file(&ledger_path);
}
