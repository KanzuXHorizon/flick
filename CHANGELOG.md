# Changelog

## 1.0.0-rc.1 (2026-12-25)
- **Brand Kit & Resources:** Added slanted geometric speed-F symbol (`brandkit/`), SVG/PNG exports, multi-resolution `flick.ico` (16–256 px), and embedded Windows `VERSIONINFO` + Per-Monitor DPI v2 manifest via `build.rs`.
- **Security Hardening:** Added pure-Rust streaming SHA-256 verification of `PresentMon-2.6.1-x64.exe` before launch; restricted discovery to application-relative directory; added corrupt config backup (`config.toml.corrupt`) and safe overwrite recovery.
- **Control Center 1.0 (6 pages):** Reorganized into `General`, `Appearance`, `Metrics`, `Position`, `Performance`, `About` with native toggle switches, backdrop opacity bar, interactive 3×3 anchor grid, `Export Diagnostics`, and `FLICK 1.0.0-rc.1` footer.
- **Everyday Polish:** Added opt-in per-user Auto Start (`HKCU\...\Run`, `--silent`), single-instance Control Center activation, and `TaskbarCreated` tray recreation after Explorer restart.
- **Packaging:** Added `FLICK-1.0.0-rc.1-win-x64-portable.zip`, per-user `install-user.ps1` / `uninstall-user.ps1`, `sign-release.ps1`, and `SHA256SUMS.txt`.
- **Qualification:** Expanded automated tests to `16/16`. Added bounded NVAPI feasibility spike (`+8.66 MiB` WS / `+3.27 MiB` Private vs NVML `+24.41` / `+20.89 MiB`).
