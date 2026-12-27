<div align="center">

# 🛡 `ssdai` — HEALTH-SSDAI

### Stop runaway AI coding agents and local LLM swap thrashing from silently eating your NVMe SSD's lifespan.

[![CI](https://img.shields.io/github/actions/workflow/status/qiuuuz/HEALTH-SSDAI/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/qiuuuz/HEALTH-SSDAI/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/qiuuuz/HEALTH-SSDAI?style=flat-square&color=00e5ff)](https://github.com/qiuuuz/HEALTH-SSDAI/releases)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-34d399?style=flat-square)](LICENSE-MIT)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-e879f9?style=flat-square)](#installation)
[![Footprint](https://img.shields.io/badge/RAM-%3C10%20MB%20%C2%B7%20Zero%20Kernel%20Drivers-38bdf8?style=flat-square)](#safety--architecture)

<br/>

<img src="assets/demo.svg" alt="HEALTH-SSDAI (ssdai) 24-bit TrueColor TUI Demo" width="100%"/>

<br/>

**Try the live TrueColor TUI safely in 5 seconds (`0 bytes` written to your SSD):**
```bash
ssdai top --demo
```

</div>

---

## Why AI Workloads Silently Kill SSDs (TBW)

Running local LLMs (`Ollama`, `LM Studio`, `llama.cpp`, `vLLM`) and autonomous coding agents (`Claude Code`, `Cursor`, `Codex`, `Aider`, custom `Python`/`Node` loops) degrades NAND flash endurance through two blind spots that standard monitors miss:

1. **Short-Lived Child Process Write Storms:** Coding agents spawn hundreds of short-lived child processes (`python`, `cargo`, `node`, `git`) that write logs, caches, or checkpoints and exit between polls. Standard monitors lose those bytes the moment the child exits. **`ssdai` latches exited child writes onto the logical parent tree.**
2. **Silent RAM → Swap / Pagefile Thrashing:** When a 70B or heavy quantized model spills past physical RAM/VRAM, the OS kernel pages gigabytes per minute onto your NVMe SSD—even after swap occupancy plateaus at 90%+. **`ssdai` tracks monotonic swap-out flow and attributes the top-RSS compute AI culprit.**
3. **Unattended Runaway Loops:** Leaving an autonomous agent running overnight can burn hundreds of gigabytes before you wake up. **`ssdai` acts as a non-destructive Circuit Breaker—atomically freezing (`NtSuspendProcess` / `SIGSTOP`) runaway AI trees so writes drop to `0 MB/s` without destroying unsaved memory state.**

---

## Why `btop`, Task Manager, or CrystalDiskInfo Isn't Enough

| Capability | `btop` / Task Manager | `CrystalDiskInfo` | **`ssdai` (HEALTH-SSDAI)** |
| --- | :---: | :---: | :---: |
| Retains bytes from **exited child processes** | ❌ | ❌ | ✅ |
| Detects **steady-state RAM → Swap thrashing** + AI culprit | ❌ | ❌ | ✅ |
| **Non-destructive Auto-Freeze** (`NtSuspendProcess` / `SIGSTOP`) | ❌ | ❌ | ✅ |
| **Zero-Admin NVMe SMART** health & AI Endurance Grade (`ssdai check`) | ❌ | Admin req. | ✅ |
| **Windows IPC Pipe Guard** (no false freeze on stdio JSON streaming) | ❌ | ❌ | ✅ |
| Shareable **SSD Wear Receipt** + `[X]` Streamer Privacy Mode | ❌ | ❌ | ✅ |

---

## Installation

### 1. One-Line Prebuilt Binary (Fastest — Zero Compile)

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/qiuuuz/HEALTH-SSDAI/main/install.ps1 | iex
```

**macOS & Linux:**
```bash
curl -fsSL https://raw.githubusercontent.com/qiuuuz/HEALTH-SSDAI/main/install.sh | sh
```

### 2. Via Cargo / `cargo-binstall`
```bash
# Instant prebuilt binary via cargo-binstall:
cargo binstall ssdai

# Or compile from source (pure Rust, zero C/C++ build tools needed):
cargo install --git https://github.com/qiuuuz/HEALTH-SSDAI
```

---

## Quickstart & Commands

### Interactive 24-bit TrueColor TUI (`ssdai top`)
```bash
ssdai top                 # Live protection (default: ARMED for [AI] processes, 10 GB budget)
ssdai top --demo          # 0-disk-write simulator (watch runaway AI auto-freeze!)
ssdai top --budget 25GB   # Raise default session budget for large model pulls
ssdai top --theme tokyo   # Start in Tokyo Night (also: cyber, emerald)
```

### Instant Zero-Admin SSD AI Readiness Card (`ssdai check`)
```bash
ssdai check               # Fastfetch-style NVMe Health %, Temp, TBW & AI Endurance Grade (A+..F)
ssdai check --json        # Machine-readable JSON output for scripts/dashboards
```

### Wrap Any AI Command + Print an "SSD Wear Receipt" (`ssdai run`)
```bash
ssdai run --budget 10GB -- python agent_loop.py
ssdai run --budget 15GB --share -- ollama run llama3.3   # Tracks companion ollama daemon + Markdown receipt!
```

### Headless Background Watchdog & Crash-Safe Recovery
```bash
ssdai watch --budget 10GB --freeze-on-thrash   # Headless guard + native OS desktop notifications
ssdai status                                   # One-shot top writers & frozen ledger check
ssdai resume --all                             # Safely thaw all frozen trees (verified by PID + start_time)
```

---

## TUI Keyboard Shortcuts

| Key | Action |
| :---: | --- |
| `↑` / `↓` | Select process tree |
| `F` | **Freeze** selected process tree immediately (`0 MB/s` writes, RAM preserved) |
| `R` | **Resume** selected frozen process tree |
| `K` | **Kill** selected process tree (with `[Y/N]` confirmation modal) |
| `B` / `+` | **Bump Budget (+10 GB)** for legitimate downloads (`ollama pull`, checkpoints) |
| `G` | Cycle Guard Mode: `ARMED (AI)` → `ARMED (ALL)` → `MONITOR ONLY` |
| `T` | Cycle 24-bit TrueColor Themes: **Cyber Neon** · **Tokyo Night** · **Matrix Emerald** |
| `X` | Toggle **Privacy / Streamer Mode** (redacts usernames, home paths & API keys for screenshots!) |
| `A` | Toggle **AI-Only** process filter |
| `S` | Open **Shareable Markdown Receipt** modal |
| `Q` | Quit |

---

## Safety & Architecture

- **100% User-Space & Zero Kernel Drivers:** Runs without Administrator/root privileges on Windows (direct volume metadata `IOCTL_STORAGE_QUERY_PROPERTY` for NVMe SMART + `IOCTL_DISK_PERFORMANCE`), macOS (`smartctl`/`diskutil`), and Linux (`smartctl`/unprivileged `sysfs`).
- **Protected Process Allowlist:** Hard-blocks freezing PID `0/1/4`, critical OS services (`explorer.exe`, `dwm.exe`, `lsass.exe`, `systemd`, `launchd`, `WindowServer`, `sshd`), `ssdai` itself, and `ssdai`'s ancestor terminal/shell chain.
- **Crash-Safe Write-Ahead Ledger:** Before suspending any process, `ssdai` persists `(pid, start_time)` to `frozen_ledger.json`. Even if your terminal crashes, `ssdai resume --all` safely thaws only verified original processes (never recycled PIDs).
- **Windows IPC Pipe Corroboration:** Cross-checks `GetProcessIoCounters` against physical volume writes so high-throughput stdio JSON streaming between IDEs and MCP/AI agents never triggers a false SSD freeze.

See [SECURITY.md](SECURITY.md) for the full threat model and safety invariants.

---

## Contributing

Want to add your favorite local AI tool or agent to the built-in detector? It takes **5 lines**—check out [CONTRIBUTING.md](CONTRIBUTING.md) or open a [New AI Signature Request](.github/ISSUE_TEMPLATE/new_ai_signature.yml)!

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
