# Changelog

All notable changes to **HEALTH-SSDAI (`ssdai`)** will be documented in this file.

## [0.1.0] - 2026-12-27

### Added
- **Standalone Desktop App (`ssdai` / `ssdai app`):** Embedded local desktop interface with Dark Glass and Frosted Light Glass themes, live 60fps disk-write and swap charts, NVMe SMART health ring, process-tree inspector, Privacy Mode redaction, and interactive Freeze / Resume / +10 GB / Terminate controls.
- **Terminal Dashboard (`ssdai top`):** `ratatui`-based TUI with 4 clean themes (`Apple Dark`, `Graphite`, `Mocha`, `Nord`), live sparklines, AI-only filter, and Privacy Mode.
- **Logical Process-Tree Write Accounting:** Boundary-shell splitting, startup baseline subtraction, and exited-child byte latching so short-lived AI worker storms are accurately attributed.
- **Monotonic Swap-Out Thrashing Detector:** Tracks kernel swap-out churn and attributes memory pressure to the top-RSS compute AI process.
- **Zero-Admin NVMe SMART Diagnostics (`ssdai check`):** Direct non-admin Win32 volume NVMe Health Log (`0x02`) + `IOCTL_DISK_PERFORMANCE`, macOS `smartctl`/`diskutil`, and Linux `smartctl`/`sysfs` fallback with `A+`–`F` endurance grading and `--json` output.
- **Safe Non-Destructive Circuit Breaker (`ssdai watch` & `ssdai run`):** Atomic `NtSuspendProcess` (Windows) & `SIGSTOP` (macOS/Linux), built-in recognition for AI IDEs and local LLM runners (`antigravity`, `agy`, `cursor`, `windsurf`, `ollama`, `llama-server`, `claude`, `codex`, `aider`, `comfyui`), write-ahead `frozen_ledger.json`, `(pid, start_time)` PID-reuse protection, Windows IPC pipe corroboration guard, native OS desktop alerts, and session wear summaries.
- **Zero-Write Simulation Mode (`--demo`):** Safe in-memory simulation of runaway AI write spikes, swap thrashing, and automatic circuit-breaking.
