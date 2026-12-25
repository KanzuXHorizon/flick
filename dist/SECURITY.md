# FLICK Security Policy & Hardening

## Architecture Guarantees
- **Zero DLL injection** into games or third-party processes.
- **Zero custom kernel drivers** or elevated background services.
- **Zero network calls, accounts, telemetry uploads, or ads.**
- **Zero Chromium, Electron, or WebView2 runtime.**

## Supply-Chain & Binary Integrity
- Upstream **Intel PresentMon v2.6.1** (MIT) is discovered strictly next to `flick.exe` (never from arbitrary `PATH`).
- **SHA-256 verification before execution:** `flick.exe` computes a streaming pure-Rust SHA-256 digest of `PresentMon-2.6.1-x64.exe` and refuses to spawn it if the hash does not match:
  `809C339627136CB618B1C702A330045614D90BED42A9A4C74F0D817D8142845A`
- `nvml.dll` is loaded exclusively from `GetSystemDirectoryW()` to prevent search-order hijacking.
- `Cargo.lock` pins all Rust crate versions.

## Child Process Isolation
- Both `flick.exe --nvml-worker` and `PresentMon-2.6.1-x64.exe` are attached to a Windows Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. Even if `flick.exe` is forcibly killed, the kernel terminates child workers immediately.

## Code Signing Status
- A reproducible Authenticode signing script is provided at `scripts/sign-release.ps1` (SHA-256 + RFC 3161 timestamping).
- **Public Authenticode signing is currently `BLOCKED`** (no publicly trusted commercial certificate configured). Do not treat unsigned builds as SmartScreen-trusted.

## Configuration Safety
- Settings are stored locally at `%APPDATA%\flick\config.toml`.
- Saves write to `config.toml.tmp` before replacing `config.toml`.
- Corrupted TOML files are backed up to `config.toml.corrupt` and safely recovered to defaults.
