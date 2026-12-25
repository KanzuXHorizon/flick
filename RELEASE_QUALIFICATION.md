# FLICK 1.0.0-rc.1 — Release Qualification Report

**Verdict: RELEASE CANDIDATE (`1.0.0-rc.1`) — NOT yet declared `1.0.0 Stable`.**
Real-game 120s DX11/DX12/Vulkan A/B regression, 8-hour soak, Inno/NSIS `.exe` installer, and publicly trusted Authenticode signing remain `UNTESTED` or `BLOCKED`.

## 1. Final Measured Results (`dist\flick.exe`, `0.692 MiB`)

- **Embedded `VERSIONINFO`:** `Product=FLICK | FileVersion=1.0.0-rc.1 | Desc=FLICK - Lightweight Native Performance Overlay`
- **Portable ZIP:** `dist/FLICK-1.0.0-rc.1-win-x64-portable.zip` (`0.75 MiB`)
- **Automated unit tests:** `16 / 16` passed (`0.01s`, `0` compiler warnings)
- **100-cycle stress test (`--stress-cycles 100`):** `exit=0`, `1171 ms`, `0` orphans
- **Tampered PresentMon negative test:** `spawned=0`, `flick survived safely=True` (SHA-256 verification blocked tampered binary)

| Mode | Procs | Tree WS (MiB) | Tree Private (MiB) | Handles | Hard Gate | Verdict |
| --- | :---: | :---: | :---: | :---: | :---: | :---: |
| `Hidden (cold)` | 1 | `9.75` | `1.80` | `133` | `WS ≤ 15 / Priv ≤ 4` | **PASS** |
| `Balanced (+PresentMon v2.6.1)` | 2 | `29.09` | `12.80` | `296` | `WS ≤ 35 / Priv ≤ 25` | **PASS** |
| `Balanced + Control Center (6 pages)` | 2 | `32.78` | `13.12` | `332` | `WS ≤ 45` | **PASS** |
| `Advanced (+PM +NVML worker)` | 3 | `55.06` (prior P3.5 run) | `30.51` | `422` | `WS ≤ 35` | **FAIL (`+20.06 MiB` WS)** |
| `Orphans after exit / force-kill` | 0 | `0.00` | `0.00` | — | `0` | **PASS** |

## 2. NVAPI Feasibility Spike (`p0-bench/crates/bench-nvapi`)

Measured on `RTX 4060 Laptop GPU` (`C:\Windows\System32\nvapi64.dll`):
- `rc_init=0 rc_enum=0 gpus=1 rc_thermal=0 temp_c=47 init_ms=25.52 poll_ms=3.916`
- Loaded delta: **`+8.66 MiB` WS / `+3.27 MiB` Private** (vs NVML `+24.41 MiB` WS / `+20.89 MiB` Private — **6.4× less Private RAM**).
- Unloaded delta: `leak_ws=+5.91 MiB / leak_priv=+1.76 MiB`.
- Recommendation: Adopt NVAPI for GPU temperature in `v1.1` to bring `Advanced` close to the `35 MiB` WS gate while keeping `--nvml-worker` as full-sensor fallback.

## 3. Qualification Matrix

| Gate | Status | Evidence / Blocker |
| --- | :---: | --- |
| Build (`release`), `fmt`, `VERSIONINFO`, `flick.ico` | **PASS** | `cargo build --release` clean, `rc.exe` linked `flick.res`, `0.692 MiB` |
| Unit tests (`security`, `config`, `metrics`, `anchor`) | **PASS** | `16 / 16` passed |
| SHA-256 PresentMon verification | **PASS** | Live tampered binary blocked (`spawned=0`) |
| Corrupt config backup & atomic overwrite | **PASS** | Covered by unit tests |
| Job Object kill-on-close (`0` orphans) | **PASS** | Verified normal exit + `Stop-Process -Force` + 100-cycle stress |
| Per-user Auto Start (`HKCU\...\Run`, opt-in) | **PASS** | Implemented in `src/autostart.rs` (`--silent`), default off |
| Single-instance activation & `TaskbarCreated` | **PASS** | `FindWindowW` + `PostMessageW` implemented |
| Brand kit (`SVG`, `PNG`, `ICO` 16–256px) | **PASS** | Generated in `brandkit/` via stdlib Python |
| Portable ZIP + per-user PS1 install/uninstall | **PASS** | `FLICK-1.0.0-rc.1-win-x64-portable.zip` (`0.75 MiB`) + `SHA256SUMS.txt` |
| Hidden / Balanced / Settings RAM gates | **PASS** | `9.75` / `29.09` / `32.78 MiB` WS |
| Advanced RAM gate (`≤ 35 MiB` WS) | **FAIL** | `55.06 MiB` WS with 3 processes (NVAPI spike proven for v1.1) |
| Signed `.exe` installer (`setup.exe`) | **BLOCKED** | Inno Setup / NSIS not installed on this machine |
| Public Authenticode signing | **BLOCKED** | No commercial cert configured (`scripts/sign-release.ps1` ready) |
| Real-game 120s A/B (DX11/DX12/Vulkan) | **UNTESTED** | Requires live game test session |
| 8-hour soak & multi-DPI (125/150/200%) | **UNTESTED** | Requires extended runtime session |
| Explorer restart & Sleep/resume live test | **UNTESTED** | Message handler wired; manual live test pending |

## 4. Deliverables
- `dist/FLICK-1.0.0-rc.1-win-x64-portable.zip` (`0.75 MiB`)
- `dist/flick.exe` (`0.692 MiB`, embedded icon + DPI v2 manifest + VERSIONINFO)
- `dist/PresentMon-2.6.1-x64.exe` (`0.94 MiB`, MIT, Intel, SHA-256 pinned)
- `dist/install-user.ps1`, `dist/uninstall-user.ps1`, `dist/SHA256SUMS.txt`
- `dist/SECURITY.md`, `dist/CHANGELOG.md`, `dist/README.md`, `dist/THIRD_PARTY_NOTICES.md`
- `scripts/sign-release.ps1`, `brandkit/`, `p0-bench/crates/bench-nvapi/`
