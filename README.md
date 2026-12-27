<div align="center">
  <img src="assets/logo.png" alt="HEALTH-SSDAI Logo" width="96" />
  <h1>HEALTH-SSDAI (<code>ssdai</code>)</h1>
  <p>
    <a href="https://github.com/qiuuuz/HEALTH-SSDAI/actions/workflows/ci.yml"><img src="https://github.com/qiuuuz/HEALTH-SSDAI/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/qiuuuz/HEALTH-SSDAI/releases"><img src="https://github.com/qiuuuz/HEALTH-SSDAI/actions/workflows/release.yml/badge.svg" alt="Release" /></a>
    <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue.svg" alt="License: MIT OR Apache-2.0" /></a>
  </p>
  <p><strong>Cross-platform SSD circuit breaker, swap-thrashing guard, and desktop monitor for local LLMs and AI agents.</strong></p>
</div>

`ssdai` is a single-binary Rust application for **Windows, macOS, and Linux** that tracks real-time NVMe/SSD write volume per process tree, detects RAM-to-swap thrashing, and automatically **freezes** runaway AI workloads before they burn through your drive's TBW endurance.

---

## Why `ssdai`

Local AI workloads and AI coding IDEs (**Antigravity / `agy`**, **Cursor**, **Windsurf**, **Claude Code**, **Codex**, **Aider**, **Ollama**, **`llama.cpp`**, **ComfyUI**) can silently generate tens to hundreds of gigabytes of SSD writes per hour through:

- **Runaway agent loops & log write-amplification** repeatedly rewriting logs, SQLite WAL files, build artifacts, caches, or checkpoints.
- **Silent swap thrashing** when model weights or context windows exceed physical RAM, hammering the pagefile/swapfile continuously.
- **Short-lived child worker storms** whose disk I/O disappears from standard process monitors the moment sub-processes exit.

`ssdai` solves this in **100% user space** (zero kernel drivers, zero root/admin required for core features) with a non-destructive circuit breaker that **pauses** offending process trees in place (`NtSuspendProcess` on Windows, `SIGSTOP` on macOS/Linux) before they burn through your drive's TBW endurance — without losing unsaved work.

> **Tip:** To guard an AI IDE itself, launch `ssdai` as a standalone desktop app or from an external terminal (not from the IDE's integrated terminal, since `SafetyGuard` protects `ssdai`'s own ancestor terminal chain).

---

## Core Capabilities

- **Standalone Desktop App (`ssdai` / `ssdai app`)** — Launches a chromeless local desktop window (Dark Glass & Frosted Light Glass) with live 60fps disk-write and swap charts, NVMe SMART health ring, process-tree inspector, and one-click **Freeze / Resume / +10 GB / Terminate** controls.
- **Terminal Dashboard (`ssdai top`)** — Lightweight `ratatui` TUI for SSH sessions and terminal-first workflows with 4 clean themes (`Apple Dark`, `Graphite`, `Mocha`, `Nord`).
- **Logical Process-Tree Accounting** — Groups child workers under their logical parent (splitting boundary shells like `bash`, `pwsh`, `cmd`), subtracts startup baselines, and latches exited-child bytes so transient worker spikes are never lost.
- **Monotonic Swap-Out Thrashing Detection** — Monitors OS swap-out churn and attributes memory pressure to the top-RSS AI compute process.
- **Zero-Admin NVMe SMART Diagnostics (`ssdai check`)** — Reads drive model, NAND health percentage, available spare, temperature, and lifetime TBW directly via Win32 `IOCTL_STORAGE_QUERY_PROPERTY` (`\\.\C:`, no admin prompt), macOS `smartctl`/`diskutil`, and Linux `smartctl`/`sysfs`.
- **Budget-Wrapped Execution (`ssdai run`)** — Runs any AI command under a strict write cap (e.g. `--budget 5GB`), freezing or stopping on breach and printing a concise session wear summary.
- **Headless Watchdog (`ssdai watch`)** — Low-overhead background guard with native OS desktop notifications and JSONL audit logging.
- **Safety-First Circuit Breaker** — Hard-coded `SafetyGuard` protects kernel PIDs, OS services, `ssdai`, and ancestor terminals; write-ahead `frozen_ledger.json` with `(pid, start_time)` verification prevents PID-reuse accidents and enables one-command crash recovery (`ssdai resume --all`).

---

## Installation

### Prebuilt Binaries

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/qiuuuz/HEALTH-SSDAI/main/install.ps1 | iex
```

**macOS & Linux:**
```bash
curl -fsSL https://raw.githubusercontent.com/qiuuuz/HEALTH-SSDAI/main/install.sh | sh
```

Or download archives directly from [GitHub Releases](https://github.com/qiuuuz/HEALTH-SSDAI/releases).

### Build from Source

Requires Rust `1.78+`:

```bash
git clone https://github.com/qiuuuz/HEALTH-SSDAI.git
cd HEALTH-SSDAI
cargo build --release
```

The compiled binary is written to `target/release/ssdai` (or `target\release\ssdai.exe` on Windows).

---

## Quick Start

```bash
# 1. Launch the standalone desktop app (default command)
ssdai

# 2. Try safely in zero-write Simulation Mode (no real processes touched)
ssdai --demo

# 3. Check NVMe SMART health & endurance grade (add --json for scripts)
ssdai check
ssdai check --json

# 4. Launch the terminal TUI dashboard
ssdai top

# 5. Wrap an AI command with a strict 5 GB write budget
ssdai run --budget 5GB -- ollama run llama3

# 6. Run as a headless background watchdog
ssdai watch --budget 10GB

# 7. Inspect active top writers & frozen trees, or resume all frozen trees
ssdai status
ssdai resume --all
```

---

## Command Reference

| Command | Description |
| --- | --- |
| `ssdai` / `ssdai app` | Launch the standalone desktop app (`--budget`, `--guard-all`, `--monitor-only`, `--port`, `--no-open`, `--demo`). |
| `ssdai top` | Launch the interactive terminal dashboard (`--budget`, `--guard-all`, `--monitor-only`, `--theme`, `--demo`). |
| `ssdai check` | Print NVMe SMART health, temperature, lifetime TBW, and AI readiness grade (`--json`). |
| `ssdai run [OPTS] -- <CMD>` | Run a command under a write budget (`--budget`, `--on-exceed freeze\|kill\|warn`, `--include-daemon`). |
| `ssdai watch` | Run headless background monitoring with native OS alerts (`--budget`, `--interval-ms`, `--guard-all`, `--freeze-on-thrash`). |
| `ssdai status` | Print a one-shot table of active top writers and any frozen process trees in the ledger. |
| `ssdai resume <PID \| --all>` | Resume a suspended process tree by PID or recover all surviving entries from `frozen_ledger.json`. |

---

## Configuration

Optional configuration is loaded from:

- **Windows:** `%APPDATA%\ssdai\config.toml`
- **macOS:** `~/Library/Application Support/ssdai/config.toml`
- **Linux:** `~/.config/ssdai/config.toml`

```toml
default_budget_bytes = 10737418240   # 10 GiB per process tree
poll_interval_ms = 1000              # Telemetry refresh interval
default_theme = "apple"              # apple | slate | mocha | nord
extra_ai_signatures = ["my-agent"]   # Custom AI process names
protected_processes = ["postgres"]   # Never auto-freeze these processes
```

---

## Safety & Architecture

- **User-Space Only:** Uses standard OS APIs (`sysinfo`, Win32 `IOCTL_STORAGE_QUERY_PROPERTY` / `NtSuspendProcess`, Unix `SIGSTOP`/`SIGCONT`, `/proc`, `smartctl`).
- **Local-Only Desktop UI:** The desktop app binds strictly to `127.0.0.1` on an ephemeral port with `Origin` header validation on all `POST` endpoints. Zero outbound network calls, zero telemetry.
- **Privacy Mode:** Toggle Privacy Mode in the desktop app or press `X` in the TUI to redact usernames, home directory paths, and API keys (`sk-`, `ghp_`, `hf_`, `AIza`, `--api-key`, `--token`, `--secret`) from displayed command lines.

See [SECURITY.md](SECURITY.md) for the full safety model and [CONTRIBUTING.md](CONTRIBUTING.md) for contributor guidelines.

---

## License

Dual-licensed under either of:

- [MIT License](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)

at your option.
