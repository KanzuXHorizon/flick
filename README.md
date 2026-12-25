<p align="center">
  <img src="brandkit/flick-wordmark.svg" alt="FLICK — Performance, without the overhead." width="360">
</p>

<h3 align="center">Ultra-lightweight native Windows performance overlay written in Rust.</h3>

<p align="center">
  <b>29.09 MiB RAM</b> vs 520.4 MiB NVIDIA Overlay + FrameView &nbsp;•&nbsp;
  Zero Chromium &nbsp;•&nbsp;
  Zero DLL injection &nbsp;•&nbsp;
  Zero kernel driver
</p>

<p align="center">
  <a href="https://flick.hzi.io.vn"><img src="https://img.shields.io/badge/website-flick.hzi.io.vn-C7EF99?style=flat-square&labelColor=0B0D10" alt="Website"></a>
  <a href="https://github.com/KanzuXHorizon/flick/releases/latest"><img src="https://img.shields.io/github/v/release/KanzuXHorizon/flick?include_prereleases&style=flat-square&color=C7EF99&labelColor=0B0D10&label=release" alt="Release"></a>
  <a href="https://github.com/KanzuXHorizon/flick/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/KanzuXHorizon/flick/ci.yml?branch=main&style=flat-square&color=C7EF99&labelColor=0B0D10&label=CI" alt="CI"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-EDF1F5?style=flat-square&labelColor=0B0D10" alt="Platform">
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Win32%20%2B%20GDI-EDF1F5?style=flat-square&labelColor=0B0D10" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-EDF1F5?style=flat-square&labelColor=0B0D10" alt="License"></a>
  <img src="https://img.shields.io/badge/Balanced%20RAM-29.09%20MiB-C7EF99?style=flat-square&labelColor=0B0D10" alt="RAM">
</p>

---

## Why FLICK?

Most gaming overlays bundle Chromium/CEF, background services, accounts, and hundreds of megabytes of resident memory just to show your FPS.

**FLICK** is a single small native Rust binary built on **Win32 + GDI/DIB** and upstream **Intel PresentMon v2.6.1** (MIT). It renders crisp anti-aliased metrics, stays out of your way, and leaves your RAM and CPU for your games.

- **~18× lower Working Set** than NVIDIA Overlay + FrameView (`29.09 MiB` vs `520.4 MiB`, **~36× lower Private Bytes**)
- **0.69 MiB** core executable (`1.88 MiB` self-contained zero-admin installer, `0.75 MiB` portable ZIP)
- **No account, no telemetry upload, no Electron/WebView**
- **SHA-256 verified PresentMon binary** + **Job Object kill-on-close** (zero orphan processes)

---

## Preview

### Control Center (Custom Dark Chrome)
<p align="center">
  <img src="docs/screenshots/control-center.png" alt="FLICK Control Center" width="760">
</p>

### Inline HUD Layouts (Single-line, Transparent)
| Signature (`FLICK Lime` accent) | Full Telemetry |
| :---: | :---: |
| <img src="docs/screenshots/hud-inline-signature.png" alt="FLICK Inline Signature HUD"> | <img src="docs/screenshots/hud-inline-full.png" alt="FLICK Inline Full HUD"> |

### Card HUD Layouts
| Minimal | Compact | Vertical |
| :---: | :---: | :---: |
| <img src="docs/screenshots/hud-minimal.png" alt="FLICK Minimal HUD"> | <img src="docs/screenshots/hud-compact.png" alt="FLICK Compact HUD"> | <img src="docs/screenshots/hud-vertical.png" alt="FLICK Vertical HUD"> |

---

## Measured Benchmarks

Measured on **Windows 11 Pro Build 26300**, **Intel Core i7-13620H (10C/16T)**, **NVIDIA RTX 4060 Laptop GPU** (Driver `32.0.16.2147`) + Intel UHD Graphics, **15.7 GB RAM**.

| Configuration | Procs | Working Set | Private Bytes | Handles | Notes |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **NVIDIA Overlay + FrameView SDK** (baseline) | 9 | `520.40 MiB` | `460.60 MiB` | — | Full CEF overlay + FrameView suite |
| **FLICK `Hidden` (cold)** | 1 | **`9.75 MiB`** | **`1.80 MiB`** | `133` | Idle in tray |
| **FLICK `Balanced` (+PresentMon v2.6.1)** | 2 | **`29.09 MiB`** | **`12.80 MiB`** | `296` | `~0.08%` CPU (16T, P3.8) |
| **FLICK `Balanced` + Control Center** | 2 | **`32.78 MiB`** | **`13.12 MiB`** | `332` | All 6 pages open |
| **FLICK `Advanced` (+PM +NVML worker)** | 3 | `55.06 MiB` | `30.51 MiB` | `422` | P3.5 run; exceeds `35 MiB` WS gate |

> **Honest comparison note:** NVIDIA Overlay + FrameView provides extra features beyond telemetry (capture, filters, Instant Replay). Numbers compare process memory footprints, not equivalent feature sets or guaranteed FPS gains.

### Renderer Bake-off (10 Hz, Isolated Prototype)
| Renderer | Working Set | Private Bytes | Avg Render | Binary Size |
| :--- | :---: | :---: | :---: | :---: |
| **GDI / DIB (selected)** | **`10.16 MiB`** | **`1.84 MiB`** | `0.516 ms` | `0.17 MiB` |
| `tiny-skia` | `18.84 MiB` | `11.01 MiB` | `0.38 ms` | — |
| Direct2D Software | `19.07 MiB` | `5.36 MiB` | `2.414 ms` | — |

### Memory Reclamation (NVML Worker Isolation)
Loading `nvml.dll` in-process leaves `+20.89 MiB` Private Bytes resident even after `nvmlShutdown` and `FreeLibrary`. FLICK isolates NVML in a child `--nvml-worker` role of the same executable — switching back from `Advanced` to `Balanced` terminates the worker and reclaims **100% (`-21.90 MiB`)** of that Private memory.

*See [RELEASE_QUALIFICATION.md](RELEASE_QUALIFICATION.md) for full details and the NVAPI feasibility spike (`+3.27 MiB` Private, planned for v1.1).*

---

## Download & Install

Grab the latest release from **[GitHub Releases](https://github.com/KanzuXHorizon/flick/releases/latest)**:

| Package | Size | Best For |
| :--- | :---: | :--- |
| [**`FLICK-1.0.0-rc.1-win-x64-setup.exe`**](https://github.com/KanzuXHorizon/flick/releases/download/v1.0.0-rc.1/FLICK-1.0.0-rc.1-win-x64-setup.exe) | `1.88 MiB` | Zero-admin per-user installer with Start Menu shortcut & uninstaller |
| [**`FLICK-1.0.0-rc.1-win-x64-portable.zip`**](https://github.com/KanzuXHorizon/flick/releases/download/v1.0.0-rc.1/FLICK-1.0.0-rc.1-win-x64-portable.zip) | `0.75 MiB` | Extract anywhere and run `flick.exe` |
| [**`SHA256SUMS.txt`**](https://github.com/KanzuXHorizon/flick/releases/download/v1.0.0-rc.1/SHA256SUMS.txt) | `<1 KiB` | Verify integrity of every release file |

> **SmartScreen Notice:** `v1.0.0-rc.1` is **not yet signed with a publicly trusted Authenticode certificate**. Windows SmartScreen may show *"Windows protected your PC"*. Verify the file hash against `SHA256SUMS.txt`, then click **More info → Run anyway** (or build from source below). Public OSS code signing is planned once eligible.

### System Requirements
- Windows 10 or Windows 11 (x64)
- To read FPS/ETW metrics without Administrator rights, your user account should be in `Performance Log Users` (standard on many dev/gaming machines; otherwise PresentMon metrics will display `--`).

---

## Features

### 4 HUD Layouts (+ Custom)
- **`Inline`** — Single horizontal transparent line inspired by FrameView (`Essential`, `Full`, and `Signature` presets)
- **`Minimal`** — Clean FPS + frametime card
- **`Compact`** — Everyday gaming strip (FPS, 1% Low, GPU, Temp, CPU, RAM)
- **`Vertical`** — Detailed vertical diagnostics stack

### 3 Resource Profiles
- **`Lite`** — CPU, RAM, and basic GPU utilization only (lowest footprint)
- **`Balanced`** *(default)* — Adds real Displayed FPS, 1% Low, Frametime, GPU latency, and VRAM via PresentMon v2.6.1
- **`Advanced`** — Adds GPU temperature, clock, and power via isolated `--nvml-worker`

### Control Center & Tray
- Custom borderless Win11 dark chrome with native DWM rounded corners, dark border, and Snap Layouts
- 6 pages: **General**, **Appearance**, **Metrics**, **Position** (3×3 anchor grid + inward-growing right/bottom anchors), **Performance**, **About** (with local Diagnostics export)
- Right-click tray menu with checkmarked submenus; double-click tray icon to open Control Center
- Optional **Start with Windows** (per-user `HKCU\...\Run`, opt-in only, launches `--silent`)

### Default Hotkeys
| Hotkey | Action |
| :--- | :--- |
| `Alt + Shift + F` | Toggle HUD visibility |
| `Alt + Shift + M` | Toggle move / drag mode |

---

## How It Works (Architecture & Security)

- **UI & Overlay:** Pure Win32 + layered GDI/DIB surface (`WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW`) with grayscale anti-aliased text compositing (`draw_aa_text()`). Click-through and no-focus during gameplay.
- **Telemetry:**
  - CPU & RAM: native Win32 APIs
  - GPU utilization & VRAM: PDH multi-engine LUID-grouped counters
  - Displayed FPS, 1% Low (30s rolling ring buffer, `≥ 60` frame warm-up), Frametime, Latency: upstream **Intel PresentMon v2.6.1** (MIT)
  - GPU Temp / Clock / Power: isolated `--nvml-worker` loading `nvml.dll` strictly from `GetSystemDirectoryW`
- **Security Hardening:**
  - **Pure-Rust SHA-256 verification** of `PresentMon-2.6.1-x64.exe` against a pinned hash before spawn (`spawned=0` verified against tampered binary)
  - **Windows Job Object (`KILL_ON_JOB_CLOSE`)** prevents orphan child processes on crash or force-kill (verified in 100-cycle stress test)
  - **Atomic TOML config** (`%APPDATA%\flick\config.toml`) with automatic corrupt backup to `config.toml.corrupt`
  - **No network calls**, no telemetry uploads, no kernel drivers, no DLL injection

---

## Build from Source

Requires Rust (`stable`, `x86_64-pc-windows-msvc`) and the Windows 10/11 SDK (`rc.exe` for embedding icon, `VERSIONINFO`, and DPI manifest).

```powershell
# Clone repository
git clone https://github.com/KanzuXHorizon/flick.git
cd flick

# Build and test main binary
cd flick
cargo fmt --check
cargo test
cargo build --release
# Output: flick/target/release/flick.exe
```

To use FPS telemetry locally, download upstream Intel **PresentMon v2.6.1** (`PresentMon-2.6.1-x64.exe`, MIT) into the same folder as `flick.exe` and verify its SHA-256 matches:

```text
809C339627136CB618B1C702A330045614D90BED42A9A4C74F0D817D8142845A
```

---

## Known Limitations (`v1.0.0-rc.1`)

We mark this release as a **Release Candidate** rather than `1.0.0 Stable` because:

1. **Unsigned binary:** No publicly trusted Authenticode cert yet (triggers SmartScreen).
2. **`Advanced` RAM gate:** `55.06 MiB` WS with 3 processes (`flick` + `PresentMon` + `--nvml-worker`) exceeds the `35 MiB` WS goal (NVAPI migration planned for v1.1).
3. **Live game matrix pending:** 120s DX11/DX12/Vulkan A/B regression and 8-hour soak tests are not yet completed.
4. **Legacy Exclusive Fullscreen:** Not supported by design (zero DLL injection). Use Borderless Fullscreen / Windowed Fullscreen.
5. **`Auto-show in games` toggle:** UI exists in General page; automatic game-detection wiring is planned for a follow-up release.

---

## Docs & License

- [CHANGELOG.md](CHANGELOG.md) — Release history
- [RELEASE_QUALIFICATION.md](RELEASE_QUALIFICATION.md) — Detailed qualification matrix & NVAPI spike
- [SECURITY.md](SECURITY.md) — Threat model, verification & vulnerability reporting
- [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) — Upstream Intel PresentMon & crate licenses
- [CONTRIBUTING.md](CONTRIBUTING.md) — Development guide
- [brandkit/BRAND.md](brandkit/BRAND.md) — Brand identity, colors & SVG/ICO assets

Licensed under the **[MIT License](LICENSE)**. Intel PresentMon v2.6.1 is © Intel Corporation (MIT).
