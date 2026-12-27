use ssdai::model::{GuardMode, SmartHealth, SmartSource, SwapMetrics, TreeStatus, WearReceipt};
use ssdai::tui::app::redact_sensitive_command;
use ssdai::tui::demo::DemoSimulator;
use ssdai::tui::receipt::{
    render_check_card_ansi, render_wear_receipt_ansi, render_wear_receipt_markdown,
};
use ssdai::tui::TuiBackend;

#[test]
fn streamer_privacy_redacts_windows_macos_linux_paths_and_api_keys() {
    let win =
        r"python C:\Users\lenov\secret-repo\agent.py --api-key sk-proj123456 --token=ghp_abc999";
    let redacted_win = redact_sensitive_command(win);
    assert!(!redacted_win.contains("lenov"));
    assert!(!redacted_win.contains("sk-proj123456"));
    assert!(!redacted_win.contains("ghp_abc999"));
    assert!(redacted_win.contains("agent.py"));
    assert!(redacted_win.contains("[REDACTED]"));

    let unix = "python3 /Users/alice/private/train.py --secret mypass /home/bob/data";
    let redacted_unix = redact_sensitive_command(unix);
    assert!(!redacted_unix.contains("alice"));
    assert!(!redacted_unix.contains("bob"));
    assert!(!redacted_unix.contains("mypass"));
    assert!(redacted_unix.contains("train.py"));
}

#[test]
fn check_card_and_wear_receipt_render_grades_and_annualized_tbw() {
    let smart = SmartHealth {
        drive_model: Some("Samsung 990 PRO 1TB".to_string()),
        health_pct: Some(96),
        percentage_used: Some(4),
        available_spare_pct: Some(100),
        temperature_c: Some(42),
        lifetime_tbw_bytes: Some(14_200_000_000_000),
        boot_written_bytes: Some(50_000_000_000),
        source: SmartSource::Win32NvmeIoctl,
    };
    let card = render_check_card_ansi(&smart, &SwapMetrics::default());
    assert!(card.contains("Samsung 990 PRO 1TB"));
    assert!(card.contains("[ A+ ]"));

    let receipt = WearReceipt {
        command_label: "ollama run llama3".to_string(),
        duration_secs: 60.0,
        child_written_bytes: 100_000_000,
        companion_daemon_name: Some("ollama".to_string()),
        companion_written_bytes: 2_000_000_000,
        peak_write_bps: 350_000_000,
        peak_swap_out_mb_per_min: 512.0,
        thrash_events: 2,
        was_frozen_or_stopped: true,
        budget_bytes: 10_000_000_000,
        prevented_bytes_est: 120_000_000_000,
    };

    let ansi = render_wear_receipt_ansi(&receipt);
    let md = render_wear_receipt_markdown(&receipt);
    assert!(ansi.contains("SSD WEAR RECEIPT"));
    assert!(ansi.contains("TBW/yr"));
    assert!(md.contains("Companion AI Daemon"));
    assert!(md.contains("HEALTH-SSDAI"));
}

#[test]
fn demo_simulator_progresses_to_auto_freeze_with_zero_disk_writes() {
    let mut sim = DemoSimulator::new();
    let mut saw_freeze_action = false;
    let mut frozen_in_tree = false;

    for _ in 0..20 {
        let (snap, actions) = sim.next_snapshot(GuardMode::ArmedAi);
        if actions.iter().any(|a| {
            matches!(
                a,
                ssdai::model::BreakerAction::Frozen {
                    root_pid: 22910,
                    ..
                }
            )
        }) {
            saw_freeze_action = true;
        }
        if snap
            .trees
            .iter()
            .any(|t| t.root_pid == 22910 && t.status == TreeStatus::Frozen)
        {
            frozen_in_tree = true;
        }
    }

    assert!(saw_freeze_action);
    assert!(frozen_in_tree);
}
