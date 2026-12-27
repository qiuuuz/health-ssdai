# Changelog

All notable changes to **HEALTH-SSDAI (`ssdai`)** will be documented in this file.

## [0.1.0] - 2026-12-27

### Added
- **24-bit TrueColor TUI (`ssdai top`):** Built with `ratatui`, featuring 3 live-switchable color themes (`Cyber Neon`, `Tokyo Night`, `Matrix Emerald`), live Disk Write & Swap-Out sparklines, `[X]` Streamer/Privacy path & API-key redactor, `[A]` AI-only filter, and `[S]` Shareable Markdown Receipt modal.
- **Logical Process-Tree Write Accounting:** Boundary-shell splitting, startup baseline subtraction, and exited-child byte latching so short-lived AI worker storms are never dropped.
- **Monotonic Swap-Out Thrashing Detector:** Tracks kernel swap-out churn and attributes the top-RSS compute AI culprit.
- **Zero-Admin NVMe SMART & AI Readiness Card (`ssdai check`):** Direct non-admin Win32 volume NVMe Health Log (`0x02`) + `IOCTL_DISK_PERFORMANCE`, macOS `smartctl`/`diskutil`, and Linux `smartctl`/unprivileged `sysfs` fallback with `A+`–`F` endurance grading.
- **Safe Non-Destructive Circuit Breaker (`ssdai watch` & `ssdai run`):** Atomic `NtSuspendProcess` (Windows) & `SIGSTOP` (macOS/Linux), write-ahead `frozen_ledger.json`, `(pid, start_time)` PID-reuse protection, Windows IPC pipe corroboration guard, native OS desktop alerts, and Shareable SSD Wear Receipts.
- **Zero-Write Demo Simulator (`ssdai top --demo`):** Safe in-memory simulation of runaway AI write spikes, swap thrashing, and automatic circuit-breaking.
