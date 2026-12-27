# Contributing to HEALTH-SSDAI (`ssdai`)

Thank you for helping protect developers' SSDs from runaway AI workloads!

## Easiest First PR: Add a New AI Process Signature (5 Lines!)

Want `ssdai` to automatically recognize a local LLM runner, image generator, or AI coding agent out of the box?

1. Open `src/config.rs`.
2. Add the lowercase executable substring to `BUILTIN_AI_SIGNATURES` (or a script keyword to `AI_CMDLINE_HINTS`).
3. Add a 2-line test assertion in `src/lib.rs` (`classifies_ai_and_boundary_shells_accurately`).
4. Run `cargo test` and open a PR!

## Local Development

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- check
cargo run -- top --demo
```

## Safety Rules for Contributors

- **Zero Disk Stress Writes:** Never write large files to disk in tests or `--demo` mode. Always use synthetic `RawProcSample` snapshots or mock `ProcessController` backends.
- **Zero C/C++ Build Scripts on Windows:** Avoid introducing crates that depend on `cc` or `cmake` on `cfg(windows)` so `x86_64-pc-windows-gnu` remains zero-setup.
- **Never Relax `SafetyGuard`:** Protected PIDs (`<= 4`), critical system services, `ssdai`, and ancestor terminal/shell PIDs must always remain unfreezable.
