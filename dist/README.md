# FLICK 1.0.0-rc.1 — Performance, without the overhead.

A lightweight, native Rust + Win32 + GDI/DIB Windows performance overlay powered by upstream **Intel PresentMon v2.6.1** (MIT).

## What's in This Release Candidate
- `flick.exe` — Native HUD + 6-page Control Center + isolated `--nvml-worker`
- `PresentMon-2.6.1-x64.exe` (MIT, Intel) — Accurate Displayed FPS, 1% Low, Frametime, and Latency telemetry (SHA-256 verified before launch)
- `install-user.ps1` / `uninstall-user.ps1` — Per-user install/uninstall in `%LOCALAPPDATA%\FLICK` (no admin required)
- `SECURITY.md`, `THIRD_PARTY_NOTICES.md`, `CHANGELOG.md`, `SHA256SUMS.txt`

## Quick Start (Portable)
1. Run `flick.exe` (or `flick.exe --silent` to start in the system tray).
2. **Double-click** the lime FLICK tray icon (or press `Alt + Shift + C`) to open **Control Center**.
3. **Right-click** the tray icon for quick visibility, layout (`Inline / Minimal / Compact / Vertical`), profile (`Lite / Balanced / Advanced`), and move toggles.

## Default Hotkeys
- `Alt + Shift + F` — Show / hide HUD
- `Alt + Shift + C` — Open / close Control Center
- `Alt + Shift + P` — Cycle layout
- `Alt + Shift + M` — Toggle move / snap mode

## Resource Profiles
- **Lite:** CPU & RAM only (lowest memory, zero GPU wake)
- **Balanced (default):** FPS + GPU/VRAM + CPU + RAM (`~28.9 MiB` WS / `~12.9 MiB` Private)
- **Advanced:** Adds GPU temp/clock/power via isolated `--nvml-worker` (higher memory; NVAPI planned for v1.1)

## Known Limitations
- Public Authenticode code signing is not yet applied (see `SECURITY.md`).
- Real-game 120s DX11/DX12/Vulkan A/B regression and 8-hour soak tests are not yet executed (Release Candidate).
- ETW FPS requires `Performance Log Users` group membership or Administrator elevation.
- Works over Borderless Windowed and Windows 11 Fullscreen Optimizations; legacy Exclusive Fullscreen is intentionally unsupported.
