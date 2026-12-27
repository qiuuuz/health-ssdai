# Security & Safety Policy — HEALTH-SSDAI (`ssdai`)

## Safety-by-Design Guarantees

1. **100% User-Space — Zero Kernel Drivers:** `ssdai` never installs kernel drivers, minifilters, or root-only eBPF modules. All monitoring, NVMe SMART queries, and process controls run strictly in standard user space.
2. **Zero Telemetry & Zero Network Calls:** `ssdai` never phones home, never collects analytics, and never opens network sockets.
3. **Non-Destructive Circuit Breaker by Default:** When an AI workload exceeds its write budget, `ssdai` suspends (`NtSuspendProcess` on Windows, `SIGSTOP` on macOS/Linux) rather than terminating it, preserving unsaved memory state until you choose to Resume (`[R]` / `ssdai resume`) or Kill (`[K]`).
4. **Hard Protected Process Guard:** `src/breaker/safety.rs` strictly refuses to suspend or terminate kernel PIDs (`<= 4`), critical OS services (`explorer.exe`, `dwm.exe`, `lsass.exe`, `systemd`, `launchd`, `WindowServer`, `sshd`), `ssdai` itself, and `ssdai`'s ancestor shell/terminal chain.
5. **PID-Reuse & Crash Recovery Protection:** Before suspending any process, `ssdai` persists `(pid, start_time)` to `frozen_ledger.json`. On resume or recovery (`ssdai resume --all`), `ssdai` verifies `start_time` against the live OS process so recycled PIDs are never signaled.

## Reporting a Vulnerability

If you discover a safety bypass (for example, a way `ssdai` could freeze a protected system process or mishandle a recycled PID), please open a private security advisory on GitHub Security Advisories rather than a public issue.
