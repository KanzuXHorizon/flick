# Contributing to FLICK

Thanks for your interest in contributing to FLICK!

## Design Principles

Before submitting a PR, keep these constraints in mind:

- **Native and lightweight:** Pure Rust + Win32 + GDI/DIB. No Chromium, Electron, WebView, or heavy UI frameworks.
- **Zero DLL injection & zero kernel drivers:** FLICK never injects into game processes or installs custom kernel drivers.
- **Honest telemetry:** Show `--` when a sensor is unavailable instead of fabricating values.
- **No unmeasured claims:** Benchmark changes against `Hidden`, `Balanced`, and `Balanced + Control Center` memory targets.

## Local Setup

1. Install Rust (`stable`, `x86_64-pc-windows-msvc`).
2. Install the Windows 10/11 SDK (provides `rc.exe` for embedding `flick.ico`, `VERSIONINFO`, and the DPI manifest).
3. Build and test:

```powershell
cd flick
cargo fmt --check
cargo test
cargo build --release
```

## Pull Request Checklist

- `cargo fmt` passes with no diff.
- `cargo test` passes with zero failures.
- No compiler warnings introduced.
- Keep commits focused and descriptive.
- If modifying UI or layout behavior, attach before/after screenshots.

## Reporting Bugs & Security Issues

- Open a GitHub Issue with your Windows build, GPU/CPU, active layout/profile, and steps to reproduce.
- For security vulnerabilities (e.g., binary verification, DLL loading, IPC), see [SECURITY.md](SECURITY.md).
