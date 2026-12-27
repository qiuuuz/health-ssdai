# HEALTH-SSDAI (`ssdai`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build `HEALTH-SSDAI` (`ssdai`), a cross-platform single-binary Rust SSD circuit breaker, zero-admin NVMe health diagnostic tool, and 24-bit TrueColor TUI for AI workloads, complete with a viral GitHub open-source launch kit in `D:\Project-Learn\APP\HEALTH-SSDAI`.

**Architecture:** Modular Rust library + CLI crate (`ssdai`) split into four strictly decoupled domains sharing `src/model.rs` and `src/config.rs`: (1) `telemetry` (boundary-shell logical process trees with exited-child byte latching, monotonic swap-out thrashing detection, and zero-admin NVMe SMART + physical disk I/O), (2) `breaker` (protected-PID guard, write-ahead `frozen_ledger.json`, Win32 `NtSuspendProcess`/Job Object & Unix `SIGSTOP`/PGID control, zero-`cc` native notifications), (3) `tui` (24-bit TrueColor `ratatui` dashboard with 3 themes, privacy redactor `[X]`, shareable receipt `[S]`, `ssdai check` card, and zero-write `--demo` simulator), and (4) GitHub viral open-source assets (CSS-animated `assets/demo.svg`, `social-preview.svg`, 1-line installers, multi-OS CI/Release workflows, and `LAUNCH_PLAYBOOK.md`).

**Tech Stack:** Rust 2021 (`stable-x86_64-pc-windows-gnu` locally; multi-OS GitHub Actions), `sysinfo 0.33` (`default-features = false`, `features = ["system", "disk"]`), `ratatui 0.29`, `crossterm 0.28`, `clap 4.5` (`derive`), `serde` / `serde_json` / `toml`, `windows-sys 0.59` + `tauri-winrt-notification 0.7` (`cfg(windows)`), `libc 0.2` (`cfg(unix)`).

**Spec:** `D:\Project-Learn\APP\HEALTH-SSDAI\docs\superpowers\specs\2026-12-27-health-ssdai-design.md`

## Global Constraints

- Target directory: `D:\Project-Learn\APP\HEALTH-SSDAI`; package name `ssdai`, binary name `ssdai` (`ssdai.exe` on Windows).
- Zero C/C++ (`cc` / `cmake`) build-script crates on Windows so `x86_64-pc-windows-gnu` links cleanly with `rustup`'s self-contained linker (no MSVC or external MSYS2 required).
- Zero stress disk writes in tests or `--demo` mode (`0 bytes` written by `--demo`; tests use synthetic snapshots or tiny `< 64 KB` temp files for ledger serialization).
- Never run `git commit` or `git push` automatically (respecting user rules and the owner's request to commit/push to GitHub themselves); maintain a spotless working tree with `.gitignore` excluding `/target` and scratch artifacts.
- Protected Process Invariant: `breaker::safety` must reject PID `0`, `1`, `4`, `std::process::id()`, all ancestor PIDs of `ssdai`, and critical system executables (`System`, `Registry`, `smss.exe`, `csrss.exe`, `wininit.exe`, `services.exe`, `lsass.exe`, `svchost.exe`, `dwm.exe`, `explorer.exe`, `systemd`, `launchd`, `WindowServer`, `sshd`).
- Windows IPC Pipe Guard: auto-freeze on Windows requires `physical_disk_write_bps` (when available from `IOCTL_DISK_PERFORMANCE`) to be at least `25%` of the tree's write rate or `>= 5 MB/s` physical writes so pure stdio JSON streaming never triggers a false freeze.

## Review Focus

1. **Short-lived child process storms:** When an AI agent spawns child PIDs that write `500 MB` and exit between polls, `session_written_bytes` on the logical parent tree must monotonically retain those `500 MB` instead of dropping back down.
2. **PID reuse before `resume`:** If a frozen PID died and the OS recycled that PID number to an unrelated process with a different `start_time`, `ledger` + `breaker` must refuse to send `NtResumeProcess`/`SIGCONT`/`SIGTERM` to the recycled PID.
3. **Windows stdio/IPC streaming false positive:** A process reporting `100 MB/s` in `GetProcessIoCounters` while `IOCTL_DISK_PERFORMANCE` reports `0 B/s` physical disk writes must NOT be auto-frozen on Windows.
4. **Path & secret leakage in Streamer Mode (`[X]`):** Paths like `C:\Users\lenov\secret-repo\agent.py --api-key sk-12345` or `/Users/alice/project --token abc` must have usernames/paths and `--api-key`/`--token`/`sk-` values redacted when privacy mode is active.
5. **Zero-duration / sub-second `ssdai run` division by zero:** Commands exiting in `< 5ms` must compute `annualized_tbw()` safely without `NaN` or `inf` in the SSD Wear Receipt.

---

### Task 1: Crate Foundation, CLI Parser, Config & Shared Domain Contract

**Files:**
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\.gitignore`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\Cargo.toml`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\lib.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\model.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\config.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\cli.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\main.rs` (minimal stub wiring modules so `cargo test` compiles)

**Interfaces:**
- Produces:
  - `cli::parse_human_bytes(s: &str) -> Result<u64, String>` (parses `"10GB"`, `"500MB"`, `"1.5TB"`, `"1024"`)
  - `cli::{Cli, Commands}` (`Top`, `Watch`, `Run`, `Check`, `Status`, `Resume`)
  - `config::{AppConfig, ProcessSignature}` with `AppConfig::load_or_default()`, `classify_process(name: &str, cmd: &str) -> (ProcessTag, bool)` (`(tag, is_ide_or_shell)`), `is_boundary_shell(name: &str) -> bool`
  - `model::{ProcessTag, GuardMode, TreeStatus, LogicalTree, SwapSeverity, SwapMetrics, SmartSource, SmartHealth, SystemSnapshot, BreakerAction, FrozenEntry, WearReceipt}`

- [ ] **Step 1: Scaffold `Cargo.toml`, `.gitignore`, and core modules with unit tests for byte parsing, AI classification, and `WearReceipt::annualized_tbw` zero-duration safety**
- [ ] **Step 2: Run `cargo test` to verify pure-Rust GNU compilation and contract tests pass**

---

### Task 2: Cross-Platform Telemetry Engine (`src/telemetry/*`)

**Files:**
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\telemetry\mod.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\telemetry\process_tree.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\telemetry\swap.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\telemetry\smart.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\tests\tree_accounting.rs`

**Interfaces:**
- Consumes: `model::*`, `config::AppConfig`
- Produces:
  - `telemetry::process_tree::{RawProcSample, TreeTracker}` with `TreeTracker::ingest_samples(&mut self, samples: &[RawProcSample], dt_secs: f64, cfg: &AppConfig, frozen_roots: &HashSet<u32>) -> Vec<LogicalTree>`
  - `telemetry::swap::SwapDetector` with `SwapDetector::update(&mut self, ram_used: u64, ram_total: u64, swap_used: u64, swap_total: u64, raw_page_out_bytes: Option<u64>, physical_disk_bps: Option<u64>, total_proc_write_bps: u64, dt_secs: f64, trees: &[LogicalTree]) -> SwapMetrics`
  - `telemetry::smart::{probe_smart_health() -> SmartHealth, probe_physical_disk_written_bytes() -> Option<u64>}` (Win32 `\\.\C:` `dwDesiredAccess = 0` + `IOCTL_STORAGE_QUERY_PROPERTY` `NVME_LOG_PAGE_HEALTH_INFO` & `IOCTL_DISK_PERFORMANCE`; macOS `smartctl`/`ioreg`; Linux `smartctl` + `/sys/class/nvme` + `/sys/block/*/stat`)
  - `telemetry::LiveTelemetryCollector` with `new(cfg: AppConfig) -> Self` and `poll(&mut self, frozen_roots: &HashSet<u32>) -> SystemSnapshot`

- [ ] **Step 1: Write failing integration tests in `tests/tree_accounting.rs` covering boundary-shell splitting, baseline subtraction, exited-child byte retention, and steady-state swap thrashing**
- [ ] **Step 2: Implement `process_tree.rs`, `swap.rs`, `smart.rs`, and `mod.rs`**
- [ ] **Step 3: Run `cargo test --test tree_accounting` and confirm all tests pass**

---

### Task 3: Safe Circuit Breaker, Crash-Safe Ledger & Notifications (`src/breaker/*`)

**Files:**
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\breaker\mod.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\breaker\safety.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\breaker\ledger.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\breaker\control_win.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\breaker\control_unix.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\breaker\notify.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\tests\breaker_safety.rs`

**Interfaces:**
- Consumes: `model::*`, `config::AppConfig`
- Produces:
  - `breaker::safety::SafetyGuard` (`new_for_current_process(ancestor_pids: HashSet<u32>) -> Self`, `can_control(&self, pid: u32, exe_name: &str) -> Result<(), String>`)
  - `breaker::ledger::FreezeLedger` (`load_from(path: PathBuf) -> Self`, `record_freeze(&mut self, entry: FrozenEntry) -> io::Result<()>`, `remove_root(&mut self, root_pid: u32) -> io::Result<()>`, `active_entries(&self) -> &[FrozenEntry]`)
  - `breaker::ProcessController` trait (real OS controller using `NtSuspendProcess`/`NtResumeProcess` on Windows & `SIGSTOP`/`SIGCONT` on Unix with `(pid, start_time)` verification + mock controller for unit tests)
  - `breaker::CircuitBreaker` (`evaluate_snapshot(&mut self, snap: &mut SystemSnapshot, mode: GuardMode, freeze_on_thrash: bool) -> Vec<BreakerAction>`, `manual_freeze_tree`, `resume_tree`, `resume_all`, `kill_tree`)

- [ ] **Step 1: Write failing tests in `tests/breaker_safety.rs` verifying protected system/self/ancestor PIDs, PID-reuse rejection on resume, Windows IPC pipe corroboration gate, and `ARMED_AI` vs `ARMED_ALL` vs `MONITOR_ONLY` policy evaluation**
- [ ] **Step 2: Implement `safety.rs`, `ledger.rs`, `control_win.rs`, `control_unix.rs`, `notify.rs`, and `mod.rs`**
- [ ] **Step 3: Run `cargo test --test breaker_safety` and confirm all tests pass**

---

### Task 4: 24-bit TrueColor TUI, Themes, Privacy Mode, Health Card, Receipt & Simulator (`src/tui/*`)

**Files:**
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\tui\mod.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\tui\theme.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\tui\app.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\tui\ui.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\tui\receipt.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\tui\demo.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\tests\receipt_and_privacy.rs`

**Interfaces:**
- Consumes: `model::*`, `config::AppConfig`, `breaker::CircuitBreaker`, `telemetry::LiveTelemetryCollector`
- Produces:
  - `tui::theme::{ThemeKind, ThemePalette}` (`CyberNeon`, `TokyoNight`, `MatrixEmerald` 24-bit RGB styles)
  - `tui::app::redact_sensitive_command(input: &str) -> String` (`[X]` Streamer/Privacy redactor)
  - `tui::receipt::{render_check_card_ansi(smart: &SmartHealth, swap: &SwapMetrics) -> String, render_wear_receipt_ansi(r: &WearReceipt) -> String, render_wear_receipt_markdown(r: &WearReceipt) -> String}`
  - `tui::demo::DemoSimulator` (deterministic 0-disk-write AI workload & swap thrashing narrative generator)
  - `tui::run_tui(cfg: AppConfig, demo_mode: bool, initial_mode: GuardMode) -> anyhow_or_io::Result<()>`

- [ ] **Step 1: Write failing tests in `tests/receipt_and_privacy.rs` testing path/API-key redaction, Markdown & ANSI receipt formatting, `ssdai check` grade card rendering, and 0-disk-write `DemoSimulator` progression into automatic freeze**
- [ ] **Step 2: Implement `theme.rs`, `app.rs`, `ui.rs`, `receipt.rs`, `demo.rs`, and `mod.rs`**
- [ ] **Step 3: Run `cargo test --test receipt_and_privacy` and confirm all tests pass**

---

### Task 5: Full CLI Subcommand Wiring & `ssdai run` Process-Group/Job Wrapper (`src/main.rs`)

**Files:**
- Modify: `D:\Project-Learn\APP\HEALTH-SSDAI\src\main.rs`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\src\runner.rs`

**Interfaces:**
- Consumes: `cli`, `config`, `model`, `telemetry`, `breaker`, `tui`
- Produces: Complete working binary supporting:
  - `ssdai` / `ssdai top [--demo] [--budget 10GB] [--guard-all | --monitor-only] [--theme cyber|tokyo|emerald]`
  - `ssdai check [--json]` (instant TrueColor NVMe AI Health Card)
  - `ssdai status` (one-shot top writers + orphaned frozen process check)
  - `ssdai watch [--budget 10GB] [--interval-ms 1000] [--freeze-on-thrash]`
  - `ssdai run [--budget 10GB] [--on-exceed freeze|kill|warn] [--share] [--include-daemon] -- <cmd> [args...]` (with companion `ollama`/`llama-server` delta detection & SSD Wear Receipt)
  - `ssdai resume [<pid> | --all]`

- [ ] **Step 1: Implement `src/runner.rs` (Windows Job Object / Unix `process_group(0)` containment, companion daemon write delta tracking, TTY vs non-TTY budget-exceed handling, signal cleanup) and wire all subcommands in `src/main.rs`**
- [ ] **Step 2: Run `cargo test` and smoke-test `ssdai check`, `ssdai status`, and `ssdai run --budget 1GB -- cmd /c echo hello` on the host**

---

### Task 6: Viral GitHub Open-Source Package, Animated SVG, CI/Release & Final Verification

**Files:**
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\assets\demo.svg` (GitHub CSP-safe pure-CSS 4-frame animated Retina TrueColor showcase)
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\assets\social-preview.svg` (`1280x640` dark OpenGraph social card)
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\README.md`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\LICENSE-MIT`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\LICENSE-APACHE`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\CONTRIBUTING.md`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\SECURITY.md`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\CHANGELOG.md`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\install.ps1`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\install.sh`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\.github\workflows\ci.yml`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\.github\workflows\release.yml`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\.github\ISSUE_TEMPLATE\bug_report.yml`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\.github\ISSUE_TEMPLATE\new_ai_signature.yml`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\.github\PULL_REQUEST_TEMPLATE.md`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\.github\FUNDING.yml`
- Create: `D:\Project-Learn\APP\HEALTH-SSDAI\docs\LAUNCH_PLAYBOOK.md`

- [ ] **Step 1: Author all GitHub open-source viral assets, CSS-animated `demo.svg`, 1-line installers, and GitHub Actions workflows**
- [ ] **Step 2: Run `cargo test`, `cargo clippy -- -D warnings`, and `cargo build --release` to verify zero warnings, small binary size, and live output of `ssdai.exe check` and `ssdai.exe status`**
