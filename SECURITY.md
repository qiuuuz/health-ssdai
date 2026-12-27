# Security & Safety Policy — HEALTH-SSDAI (`ssdai`)

## Safety-by-Design Guarantees

1. **100% User-Space — Zero Kernel Drivers:** `ssdai` never installs kernel drivers, minifilters, or root-only eBPF modules. All monitoring, NVMe SMART queries, and process controls run strictly in standard user space.
2. **Zero External Telemetry — Localhost-Only UI:** `ssdai` makes zero outbound network calls and collects no analytics. When running the desktop app (`ssdai` / `ssdai app`), the embedded HTTP server binds exclusively to loopback (`127.0.0.1`) and enforces strict `Origin` header validation on all state-mutating `POST` endpoints.
3. **Non-Destructive Circuit Breaker by Default:** When an AI workload exceeds its write budget, `ssdai` suspends (`NtSuspendProcess` on Windows, `SIGSTOP` on macOS/Linux) rather than terminating it, preserving unsaved memory state until you choose to Resume (`ssdai resume`) or Terminate.
4. **Hard Protected Process Guard:** `src/breaker/safety.rs` strictly refuses to suspend or terminate kernel PIDs (`<= 4`), critical OS services (`explorer.exe`, `dwm.exe`, `lsass.exe`, `systemd`, `launchd`, `WindowServer`, `sshd`), `ssdai` itself, and `ssdai`'s ancestor shell/terminal chain.
5. **PID-Reuse & Crash Recovery Protection:** Before suspending any process, `ssdai` persists `(pid, start_time)` to `frozen_ledger.json`. On resume or recovery (`ssdai resume --all`), `ssdai` verifies `start_time` against the live OS process so recycled PIDs are never signaled.

## Reporting a Vulnerability

If you discover a safety bypass (for example, a way `ssdai` could freeze a protected system process, bypass loopback `Origin` validation, or mishandle a recycled PID), please open a private security advisory on GitHub Security Advisories rather than a public issue.
