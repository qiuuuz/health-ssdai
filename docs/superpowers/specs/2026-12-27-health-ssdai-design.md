# HEALTH-SSDAI (`ssdai`) — Architecture & GitHub Viral Launch Specification

- **Target Directory:** `D:\Project-Learn\APP\HEALTH-SSDAI`
- **Package / Crate Name:** `ssdai` (Repository: `HEALTH-SSDAI`, Binary: `ssdai` / `ssdai.exe`)
- **Target Platforms:** Windows (`x86_64`), macOS (`aarch64` Apple Silicon & `x86_64`), Linux (`x86_64` & `aarch64`)
- **License:** Dual `MIT OR Apache-2.0`

---

## 1. Intent & Problem Statement

Autonomous AI coding agents (`claude`, `codex`, `cursor`, `aider`, custom Python/Node agent loops) and local LLM runtimes (`ollama`, `LM Studio`, `llama-server`, `vllm`) can silently wear out NVMe/SSD lifespan (TBW — Terabytes Written) through two distinct mechanisms:

1. **Runaway Process-Tree Disk Writes:** Unattended retry loops, gigabyte-scale debug/trace logs, repeated checkpointing, or infinite build/index loops across short-lived child processes.
2. **Silent RAM → Swap / Pagefile Thrashing:** Oversized local models overflowing physical RAM/VRAM cause the OS kernel to continuously page gigabytes per minute onto the SSD—activity that standard per-process file-write monitors miss completely.

**HEALTH-SSDAI (`ssdai`)** is a zero-dependency, `< 10 MB` RAM single-binary Rust utility that tracks **process-tree write budgets** (retaining exited child writes), detects **monotonic kernel swap-out churn**, reads **zero-admin NVMe SMART health**, and acts as a **non-destructive SSD Circuit Breaker**—freezing runaway AI workloads in place before hundreds of gigabytes of NAND endurance are burned.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- **Universal Single Binary (`< 3 MB` stripped, `< 10 MB` RAM, `< 1%` CPU):** Compiles cleanly on Windows (`x86_64-pc-windows-gnu` via self-contained `rustup` linker with zero Visual Studio C++ or MSYS2 dependency), macOS, and Linux.
- **Byte-Accurate Logical Process-Tree Accounting:** Aggregates writes per logical application/AI root tree, latches bytes from exited short-lived child processes, subtracts startup baseline bytes, and corroborates Windows process writes against physical volume writes (`IOCTL_DISK_PERFORMANCE`) to eliminate stdio/IPC pipe false positives.
- **True Monotonic Swap-Thrashing Detection:** Measures active kernel page-out / swap-out flow (`bytes/sec` & `MB/min`) rather than static swap occupancy so steady-state thrashing when swap is full is still caught.
- **Zero-Admin NVMe SMART & Endurance Card (`ssdai check`):** Reads NVMe health (`Percentage Used`, `Available Spare`, `Temperature`, `Lifetime TBW`) without Administrator/root rights on Windows (via volume metadata `IOCTL_STORAGE_QUERY_PROPERTY` on `\\.\C:`) and macOS (`smartctl` / `ioreg` / `diskutil`), with unprivileged Linux `sysfs` temperature + physical sector-write fallbacks.
- **Safe Non-Destructive Circuit Breaker (Freeze First + Crash Recovery):** Uses atomic kernel suspension (`NtSuspendProcess` on Windows, `SIGSTOP` on macOS/Linux) backed by a write-ahead `frozen_ledger.json` and `(pid, start_time)` validation so processes never vanish unexpectedly and crashed sessions can always be thawed via `ssdai resume --all`.
- **24-bit TrueColor TUI (`ratatui`) + Live Themes + Streamer Privacy Mode:** Ships with 3 live-switchable TrueColor palettes (`[T]`: *Cyber Neon*, *Tokyo Night*, *Matrix Emerald*), `[X]` Privacy/Streamer path redaction for safe social screenshots, `[S]` Shareable Markdown Receipt export, and a zero-disk-write `--demo` simulator.
- **GitHub Trending ("FYP") Launch Package:** Includes a CSS-animated Retina vector `assets/demo.svg`, `1280x640` OpenGraph social card, 1-line binary installers (`install.ps1` & `install.sh`), multi-OS GitHub Actions CI + Release pipelines, and a copy-pasteable `docs/LAUNCH_PLAYBOOK.md`.

### Non-Goals (v1)
- Kernel drivers, minifilters, or root-only eBPF modules (v1 is 100% user-space for zero-friction adoption and security trust).
- RAM-disk redirection (stealing RAM worsens LLM swap thrashing).
- Heavy WebView/Electron desktop wrappers.

### Anti-Goals (Hard Safety Invariants)
- **Zero Stress Writes:** Unit tests, integration tests, and `--demo` mode must **never** write large files to test budgets; budget tests use injected mock/synthetic telemetry or tiny `< 64 KB` temp buffers.
- **Never Freeze System or Ancestor Processes:** Strict allowlist blocks freezing PID 0/1/4, OS services, window managers (`explorer.exe`, `dwm.exe`, `WindowServer`, `systemd`), `sshd`, `ssdai` itself, and `ssdai`'s own ancestor terminal/shell chain.
- **Zero `cc` / C++ Build Scripts on Windows:** No crate in the Windows dependency graph may invoke `cc` or require external `gcc.exe` / `cl.exe`.
- **No Unsolicited Git Remote Actions:** Everything is initialized and committed cleanly in `D:\Project-Learn\APP\HEALTH-SSDAI` ready for the owner to push to GitHub themselves.

---

## 3. Architecture & Data Flow

```mermaid
flowchart LR
    OS["OS Kernel APIs (Win32 / XNU / Linux proc+sysfs)"] --> T1["Process-Tree & Exited-Child Aggregator"]
    OS --> T2["Monotonic Swap-Out Thrashing Detector"]
    OS --> T3["Zero-Admin NVMe SMART & Physical Disk Probe"]

    T1 --> E["Policy & Budget Engine"]
    T2 --> E
    T3 --> E

    E --> B1["Safe Circuit Breaker (NtSuspendProcess / SIGSTOP)"]
    E --> B2["Write-Ahead Ledger (frozen_ledger.json)"]
    E --> B3["Native OS Toast / Alert & JSONL Audit Log"]

    E --> U1["24-bit TrueColor TUI (ssdai top / --demo)"]
    E --> U2["Command Wrapper & Wear Receipt (ssdai run)"]
    T3 --> U3["Neofetch-Style Health Card (ssdai check)"]
```

### Key Design Decisions (Engineering Rulings)
1. **Default Auto-Freeze Scope (`AI`-Armed by Default):** Out of the box, automatic budget freezing (`10.0 GB` default budget) applies **only to `AI`-tagged process trees** (`ollama`, `llama-server`, `lmstudio`, `vllm`, `claude`, `codex`, `cursor` agent workers, `aider`, `python`, `node`/`bun` AI scripts, etc.). Non-AI trees (`DEV`/`SYS`, browsers, compilers) default to **Alert-Only (`WARN`)** unless the user toggles `[G]` to `ARMED (ALL)` or passes `--guard-all`. `ssdai top` starts in `ARMED (AI)` mode with a 1-key `[G]` toggle (`ARMED (AI)` → `ARMED (ALL)` → `MONITOR ONLY`) and `[B]` quick `+10 GB` budget bump (e.g. for legitimate `ollama pull` model downloads).
2. **Swap Thrashing Policy (Alert + Attribution by Default, Opt-In Freeze):** Swap thrashing triggers a high-visibility red alert + desktop notification attributing the top-RSS `[AI]` process tree and annualized swap burn rate by default, while automatic freeze on swap thrashing is opt-in via `--freeze-on-thrash` (requiring sustained `> 500 MB/min` page-outs for `>= 60s` at `> 90%` RAM, targeting only compute `[AI]` processes and never IDEs).
3. **`ssdai run` Budget-Trip Lifecycle (TTY vs Headless):**
   - Uses a Windows **Job Object** / Unix **Process Group (`setpgid`)** for race-free containment.
   - If attached to an interactive TTY (`--on-exceed freeze`, default): freezes the workload tree and shows an inline recovery prompt (`[R]esume (+5 GB) | [K]ill & Print Receipt`), never exiting while children remain stopped (preventing POSIX orphaned-stop `SIGHUP` kills).
   - If `stdin` is non-TTY / headless CI: defaults to terminating the tree cleanly (`exit code 78`) and printing the SSD Wear Receipt so batch pipelines never hang indefinitely in RAM.
4. **Companion Daemon Attribution (`ollama serve`):** When `ssdai run` wraps a thin AI client (`ollama run ...`), it monitors both the spawned child tree **and** any active local AI server daemon (`ollama`, `llama-server`), displaying a *"Companion Daemon Writes"* line on the receipt so local LLM runs never falsely show `0 B` (freezing the shared daemon only if `--include-daemon` is set).
5. **Windows IPC Pipe Write Corroboration:** On Windows, where `GetProcessIoCounters` includes stdio/named-pipe traffic, auto-freeze requires physical volume writes (`IOCTL_DISK_PERFORMANCE` delta on `\\.\C:`) to corroborate at least `25%` of the window's write delta so pure JSON stdio streaming between an IDE and an MCP/AI agent never triggers a false SSD freeze.
6. **Zero-`cc` Notification Stack:** Replaces `notify-rust` with `tauri-winrt-notification` (PowerShell AUMID) on Windows, `/usr/bin/osascript` on macOS, and `notify-send` + terminal BEL fallback on Linux—eliminating ~65 transitive crates and C/Objective-C build scripts.

---

## 4. Repository File Layout & Module Boundaries

```text
D:\Project-Learn\APP\HEALTH-SSDAI\
├── Cargo.toml                   # Package `ssdai`, thin-LTO, strip=true, zero-cc deps, binstall metadata
├── LICENSE-MIT
├── LICENSE-APACHE
├── README.md                    # Viral 5-second hook, animated demo.svg, 1-line installs, comparison table
├── CHANGELOG.md
├── CONTRIBUTING.md              # Includes 10-line "Add an AI Process Signature" good-first-issue guide
├── SECURITY.md                  # User-space safety guarantees, no telemetry, crash-recovery docs
├── install.ps1                  # Windows 1-line binary installer with SHA256 verification
├── install.sh                   # macOS/Linux 1-line binary installer with SHA256 verification
├── assets/
│   ├── demo.svg                 # GitHub CSP-safe pure-CSS animated 4-frame TrueColor vector showcase
│   └── social-preview.svg       # 1280x640 dark OpenGraph social card for GitHub Repo Settings
├── docs/
│   ├── LAUNCH_PLAYBOOK.md       # Step-by-step GitHub Trending, r/LocalLLaMA, r/rust, Show HN & X guide
│   └── superpowers/
│       ├── specs/2026-12-27-health-ssdai-design.md
│       └── plans/               # Implementation plan (created after spec approval)
├── .github/
│   ├── FUNDING.yml
│   ├── PULL_REQUEST_TEMPLATE.md
│   ├── ISSUE_TEMPLATE/
│   │   ├── bug_report.yml
│   │   └── new_ai_signature.yml # Easy community contribution funnel
│   └── workflows/
│       ├── ci.yml               # fmt, clippy, test matrix across Ubuntu, Windows, macOS
│       └── release.yml          # Multi-arch binary release builder + SHA256SUMS on v* tags
├── src/
│   ├── main.rs                  # CLI entrypoint (`top`, `watch`, `run`, `check`, `status`, `resume`)
│   ├── lib.rs                   # Library exports for integration tests
│   ├── cli.rs                   # Clap v4 derive subcommands & human byte-size parser (`10GB`, `500MB`)
│   ├── config.rs                # TOML config loader, default AI signatures, protected process rules
│   ├── model.rs                 # Core domain types (LogicalTree, SwapMetrics, SmartHealth, GuardMode, Receipt)
│   ├── telemetry/
│   │   ├── mod.rs               # Unified TelemetryCollector trait & live system poller
│   │   ├── process_tree.rs      # Boundary-shell tree grouping, baseline subtraction, dead-child byte latch
│   │   ├── swap.rs              # Monotonic page-out / swap-out rate detector (Win32 / macOS / Linux)
│   │   └── smart.rs             # Zero-admin Win32 volume NVMe IOCTL, macOS ioreg/smartctl, Linux sysfs
│   ├── breaker/
│   │   ├── mod.rs               # Policy evaluator (ARMED_AI, ARMED_ALL, MONITOR) & action coordinator
│   │   ├── safety.rs            # Protected PID / system name / self + ancestor shell guard
│   │   ├── ledger.rs            # Atomic `frozen_ledger.json` write-ahead persistence & orphan scanner
│   │   ├── control_win.rs       # `NtSuspendProcess`/`NtResumeProcess`, Job Objects, `(pid, create_time)` check
│   │   ├── control_unix.rs      # `SIGSTOP`/`SIGCONT`, process groups, 2-pass top-down convergence
│   │   └── notify.rs            # Platform-native toast notifications + JSONL event log
│   └── tui/
│       ├── mod.rs               # Terminal lifecycle, raw-mode panic restore hook, event loop
│       ├── app.rs               # TUI state, keybinds (`F/R/K/B/G/T/X/S/A/Q`), Privacy redactor
│       ├── theme.rs             # 24-bit TrueColor palettes (Cyber Neon, Tokyo Night, Matrix Emerald)
│       ├── ui.rs                # Ratatui layout: health header, RAM/Swap sparklines, tree table, modals
│       ├── receipt.rs           # TrueColor ANSI & `--share` Markdown "SSD Wear Receipt" + `ssdai check` card
│       └── demo.rs              # Zero-disk-write deterministic narrative simulator (`ssdai top --demo`)
└── tests/
    ├── tree_accounting.rs       # Exited-child byte latching, boundary shells, baseline subtraction
    ├── breaker_safety.rs        # Ancestor/system PID protection, Windows IPC pipe corroboration, ledger recovery
    └── receipt_and_privacy.rs   # Streamer path redaction, annualized TBW math, Markdown share card
```

---

## 5. Viral CLI & GitHub Growth Features ("GitHub FYP" Engine)

1. **CSS-Animated Retina `assets/demo.svg`:** Uses GitHub-allowed pure CSS `@keyframes` inside `<img src="assets/demo.svg">` to animate 4 crisp TrueColor scenes (Normal AI Run → `840 MB/s` + `SWAP ⚠ THRASHING` Spike → Automatic `❄ FROZEN` Circuit Break at `10.00 GB` → `SSD Wear Receipt`). Loads instantly at `< 90 KB` with zero GIF blur.
2. **`ssdai check` — Instant "SSD AI Readiness & Health Card":** Runs in `< 300ms` with zero config and prints a `fastfetch`-style TrueColor NVMe diagnostic card (Drive Model, Health %, Temperature, Lifetime TBW, Swap Pressure, and an **`A+` to `F` AI Endurance Grade**)—designed specifically so `r/LocalLLaMA` and X users reply to threads sharing their SSD cards.
3. **Relatable Damage Math + `[S]` Shareable Receipt:** Converts raw session bytes into **Annualized TBW Burn Rate** (*"At this loop's rate, it would burn 946 TBW/yr — 1.5x a 1TB NVMe's lifetime warranty"*) and **Estimated NAND Wear Prevented**, with 1-key `[S]` / `--share` Markdown output.
4. **`[X]` Streamer / Privacy Mode:** 1-key redaction of usernames, home paths, and secret CLI tokens in the TUI so developers can screenshot and share without leaking private client paths.
5. **Contributor Magnet (`new_ai_signature.yml` + `CONTRIBUTING.md`):** Makes adding new AI tool signatures (`comfyui`, `open-webui`, `goose`, `jan`, `koboldcpp`) a 5-line PR, driving early stars, forks, and community PR velocity.

---

## 6. Subagent Implementation Strategy (Post-Approval)

Following `superpowers:writing-plans` and `superpowers:subagent-driven-development`, implementation will be decomposed into isolated, test-driven tasks executed by dedicated specialist subagents with independent code-review gates after every task:

```mermaid
flowchart TD
    S0["Task 1: Rust Toolchain Setup + Core Contract (Cargo.toml, cli.rs, config.rs, model.rs)"] --> S1["Task 2 (Telemetry Subagent): Process-Tree Accounting, Swap-Out & Zero-Admin NVMe SMART"]
    S1 --> S2["Task 3 (Circuit Breaker Subagent): Safety Guard, Frozen Ledger, Win32/Unix Freeze & Notifications"]
    S2 --> S3["Task 4 (TrueColor TUI & Receipt Subagent): Ratatui Themes, Privacy Mode, Health Card, Receipt & --demo"]
    S3 --> S4["Task 5 (CLI & Wrapper Integration Subagent): top, watch, run (Job/PGID), check, status, resume"]
    S4 --> S5["Task 6 (Open-Source Growth Subagent): Animated demo.svg, Viral README, Installers, CI/Release & Launch Playbook"]
    S5 --> S6["Final Whole-Repo Review + Live Binary Verification on Windows Host"]
```
