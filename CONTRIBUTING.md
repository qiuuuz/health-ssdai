# Contributing to HEALTH-SSDAI (`ssdai`)

Thank you for contributing to `ssdai`.

## Adding a New AI Process Signature

To add built-in recognition for a local LLM runner, image generator, or AI coding agent:

1. Open `src/config.rs`.
2. Add the lowercase executable substring to `BUILTIN_AI_SIGNATURES` (or a script keyword to `AI_CMDLINE_HINTS`).
3. Add a test assertion in `src/lib.rs` (`classifies_ai_and_boundary_shells_accurately`).
4. Run `cargo test` and open a pull request.

## Local Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo run -- check
cargo run -- --demo
```

## Engineering & Safety Rules

- **Zero Disk Stress Writes:** Never write large files to disk in tests or `--demo` mode. Always use synthetic `RawProcSample` snapshots or mock `ProcessController` backends.
- **Zero C/C++ Build Scripts on Windows:** Avoid introducing crates that depend on `cc`, `cmake`, or `raw-dylib` on `cfg(windows)` so `x86_64-pc-windows-gnu` builds cleanly without MSVC.
- **Never Relax `SafetyGuard`:** Protected PIDs (`<= 4`), critical system services, `ssdai`, and ancestor terminal/shell PIDs must always remain unfreezable.
