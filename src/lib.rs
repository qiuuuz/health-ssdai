pub mod breaker;
pub mod cli;
pub mod config;
pub mod gui;
pub mod model;
pub mod telemetry;
pub mod tui;

#[cfg(test)]
mod contract_tests {
    use crate::cli::parse_human_bytes;
    use crate::config::{is_boundary_shell, AppConfig};
    use crate::model::{ProcessTag, WearReceipt};

    #[test]
    fn parses_human_byte_budgets_cleanly() {
        assert_eq!(parse_human_bytes("10GB").unwrap(), 10 * 1024 * 1024 * 1024);
        assert_eq!(parse_human_bytes("500 mb").unwrap(), 500 * 1024 * 1024);
        assert_eq!(
            parse_human_bytes("1.5TB").unwrap(),
            (1.5 * 1024.0 * 1024.0 * 1024.0 * 1024.0) as u64
        );
        assert_eq!(parse_human_bytes("4096").unwrap(), 4096);
        assert!(parse_human_bytes("-5GB").is_err());
        assert!(parse_human_bytes("10XB").is_err());
    }

    #[test]
    fn classifies_ai_and_boundary_shells_accurately() {
        let cfg = AppConfig::default();
        assert_eq!(
            cfg.classify_process("ollama.exe", "ollama serve"),
            (ProcessTag::Ai, false)
        );
        assert_eq!(
            cfg.classify_process("antigravity.exe", "antigravity --daemon"),
            (ProcessTag::Ai, false)
        );
        assert_eq!(
            cfg.classify_process("agy.exe", "agy run"),
            (ProcessTag::Ai, false)
        );
        assert_eq!(
            cfg.classify_process("Cursor.exe", "Cursor.exe"),
            (ProcessTag::Ai, true)
        );
        assert_eq!(
            cfg.classify_process("windsurf", "windsurf ."),
            (ProcessTag::Ai, true)
        );
        assert_eq!(
            cfg.classify_process("python.exe", "python train.py --epochs 100"),
            (ProcessTag::Ai, false)
        );
        assert_eq!(
            cfg.classify_process("python3", "python3 -m http.server"),
            (ProcessTag::Dev, false)
        );
        assert_eq!(
            cfg.classify_process("svchost.exe", "svchost.exe -k netsvcs"),
            (ProcessTag::System, false)
        );
        assert!(is_boundary_shell("powershell.exe"));
        assert!(is_boundary_shell("WindowsTerminal.exe"));
        assert!(is_boundary_shell("zsh"));
        assert!(!is_boundary_shell("ollama"));
    }

    #[test]
    fn wear_receipt_annualized_tbw_never_divides_by_zero() {
        let r = WearReceipt {
            command_label: "echo fast".to_string(),
            duration_secs: 0.0,
            child_written_bytes: 1_000_000,
            companion_daemon_name: None,
            companion_written_bytes: 0,
            peak_write_bps: 1_000_000,
            peak_swap_out_mb_per_min: 0.0,
            thrash_events: 0,
            was_frozen_or_stopped: false,
            budget_bytes: 10_000_000_000,
            prevented_bytes_est: 0,
        };
        let tbw = r.annualized_tbw();
        assert!(tbw.is_finite());
        assert!(tbw > 0.0);
    }
}
