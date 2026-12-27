use std::collections::HashSet;

use ssdai::config::AppConfig;
use ssdai::model::{ProcessTag, SwapSeverity};
use ssdai::telemetry::process_tree::{RawProcSample, TreeTracker};
use ssdai::telemetry::swap::SwapDetector;

fn sample(
    pid: u32,
    parent_pid: Option<u32>,
    start_time: u64,
    name: &str,
    cmd: &str,
    written: u64,
    rss: u64,
) -> RawProcSample {
    RawProcSample {
        pid,
        parent_pid,
        start_time,
        name: name.to_string(),
        cmd: cmd.to_string(),
        total_written_bytes: written,
        rss_bytes: rss,
        unreadable_io: false,
    }
}

#[test]
fn boundary_shells_split_independent_ai_trees_and_subtract_startup_baseline() {
    let cfg = AppConfig::default();
    let mut tracker = TreeTracker::new();
    let frozen = HashSet::new();

    // Tick 0: powershell hosts both ollama and python train.py, with pre-existing writes.
    let tick0 = vec![
        sample(
            100,
            Some(4),
            10,
            "powershell.exe",
            "powershell.exe",
            50_000,
            30_000_000,
        ),
        sample(
            200,
            Some(100),
            20,
            "ollama.exe",
            "ollama serve",
            5_000_000_000,
            4_000_000_000,
        ),
        sample(
            300,
            Some(100),
            30,
            "python.exe",
            "python train.py",
            2_000_000_000,
            1_500_000_000,
        ),
    ];
    let trees0 = tracker.ingest_samples(&tick0, 1.0, &cfg, &frozen);

    let ollama = trees0
        .iter()
        .find(|t| t.root_pid == 200)
        .expect("ollama is its own root");
    let py = trees0
        .iter()
        .find(|t| t.root_pid == 300)
        .expect("python is its own root");
    assert_eq!(ollama.tag, ProcessTag::Ai);
    assert_eq!(py.tag, ProcessTag::Ai);
    // Startup baseline subtracted: session writes start at 0!
    assert_eq!(ollama.session_written_bytes, 0);
    assert_eq!(py.session_written_bytes, 0);
}

#[test]
fn exited_short_lived_child_writes_are_retained_on_parent_tree() {
    let cfg = AppConfig::default();
    let mut tracker = TreeTracker::new();
    let frozen = HashSet::new();

    // Tick 0: AI coding agent starts.
    let tick0 = vec![sample(
        500,
        Some(100),
        1000,
        "claude.exe",
        "claude --agent",
        1_000_000,
        200_000_000,
    )];
    tracker.ingest_samples(&tick0, 1.0, &cfg, &frozen);

    // Tick 1: Agent spawns a short-lived worker child (PID 501) that writes 500 MB.
    let tick1 = vec![
        sample(
            500,
            Some(100),
            1000,
            "claude.exe",
            "claude --agent",
            1_000_000,
            200_000_000,
        ),
        sample(
            501,
            Some(500),
            1005,
            "python.exe",
            "python worker.py",
            500_000_000,
            150_000_000,
        ),
    ];
    let trees1 = tracker.ingest_samples(&tick1, 1.0, &cfg, &frozen);
    let agent1 = trees1.iter().find(|t| t.root_pid == 500).unwrap();
    assert_eq!(agent1.session_written_bytes, 500_000_000);

    // Tick 2: Worker child (PID 501) exits! Its 500 MB must remain latched on PID 500.
    let tick2 = vec![sample(
        500,
        Some(100),
        1000,
        "claude.exe",
        "claude --agent",
        1_500_000,
        200_000_000,
    )];
    let trees2 = tracker.ingest_samples(&tick2, 1.0, &cfg, &frozen);
    let agent2 = trees2.iter().find(|t| t.root_pid == 500).unwrap();
    assert_eq!(agent2.session_written_bytes, 500_500_000);
}

#[test]
fn swap_detector_catches_steady_state_thrashing_and_attributes_compute_ai_not_ide() {
    let cfg = AppConfig::default();
    let mut tracker = TreeTracker::new();
    let mut swap = SwapDetector::new();
    let frozen = HashSet::new();

    let procs = vec![
        sample(10, Some(4), 1, "cursor.exe", "cursor", 0, 5_000_000_000),
        sample(
            20,
            Some(10),
            2,
            "ollama.exe",
            "ollama serve",
            0,
            8_000_000_000,
        ),
    ];
    let trees = tracker.ingest_samples(&procs, 1.0, &cfg, &frozen);

    let ram_total = 16 * 1024 * 1024 * 1024;
    let ram_used = 15 * 1024 * 1024 * 1024; // 93.75% RAM
    let swap_total = 16 * 1024 * 1024 * 1024;
    let swap_used = 14 * 1024 * 1024 * 1024; // saturated swap occupancy (0 delta!)

    // Initial baseline reading of monotonic page-outs.
    swap.update(
        ram_used,
        ram_total,
        swap_used,
        swap_total,
        Some(100 * 1024 * 1024),
        None,
        0,
        1.0,
        &trees,
        &cfg,
    );

    // 1 second later: swap occupancy stayed at 14 GB, but monotonic page-outs jumped +20 MB/s (1200 MB/min)!
    let metrics = swap.update(
        ram_used,
        ram_total,
        swap_used,
        swap_total,
        Some(120 * 1024 * 1024),
        None,
        0,
        1.0,
        &trees,
        &cfg,
    );

    assert_eq!(metrics.severity, SwapSeverity::Thrashing);
    assert!(metrics.swap_out_mb_per_min >= 1100.0);
    let culprit = metrics
        .top_ai_culprit
        .expect("should attribute top compute AI");
    assert_eq!(culprit.0, 20);
    assert_eq!(culprit.1, "ollama.exe");
}
