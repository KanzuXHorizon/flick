use crate::collectors::fps_presentmon::find_presentmon_exe;
use crate::collectors::is_on_battery;
use crate::config::FlickConfig;
use crate::metrics::HudSnapshot;
use crate::security::{verify_sha256, EXPECTED_PRESENTMON_SHA256};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::core::{w, PWSTR};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Default)]
pub struct RuntimeDiagnostics {
    pub fps_status: String,
    pub fps_raw_stderr: String,
    pub gpu_status: String,
    pub active_game: String,
    pub snapshot: HudSnapshot,
}

pub fn redact_user_paths(input: &str) -> String {
    let mut out = input.to_string();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        if !profile.is_empty() {
            out = out.replace(&profile, "%USERPROFILE%");
            out = out.replace(&profile.replace('\\', "/"), "%USERPROFILE%");
        }
    }
    if let Ok(user) = std::env::var("USERNAME") {
        if user.len() >= 3 {
            out = out.replace(&user, "<USER>");
        }
    }
    out
}

fn read_reg_string(subkey: windows::core::PCWSTR, name: windows::core::PCWSTR) -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey, Some(0), KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut buf = [0u16; 256];
        let mut cb = (buf.len() * 2) as u32;
        let ok = RegQueryValueExW(
            hkey,
            name,
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut cb),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if !ok {
            return None;
        }
        let n = (cb as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..n]);
        let trimmed = s.trim_end_matches('\0').trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

fn read_windows_version() -> String {
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let prod = read_reg_string(key, w!("ProductName")).unwrap_or_else(|| "Windows".into());
    let disp = read_reg_string(key, w!("DisplayVersion")).unwrap_or_default();
    let build = read_reg_string(key, w!("CurrentBuild")).unwrap_or_else(|| "?".into());
    if disp.is_empty() {
        format!("{prod} (Build {build})")
    } else {
        format!("{prod} {disp} (Build {build})")
    }
}

fn sid_is_enabled(whoami_output: &str, sid: &str) -> bool {
    whoami_output.lines().any(|line| {
        let up = line.to_ascii_uppercase();
        up.contains(sid) && !up.contains("DENY ONLY") && up.contains("ENABLED GROUP")
    })
}

fn check_group_memberships() -> (bool, bool) {
    // Runs only on explicit Export Diagnostics click (never during runtime polling).
    let out = Command::new("whoami")
        .arg("/groups")
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let Ok(out) = out else {
        return (false, false);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    // Well-known SIDs: Administrators = S-1-5-32-544, Performance Log Users = S-1-5-32-559
    let is_admin = sid_is_enabled(&text, "S-1-5-32-544");
    let in_perf_log_users = sid_is_enabled(&text, "S-1-5-32-559");
    (is_admin, in_perf_log_users)
}

pub fn short_gpu_name() -> String {
    unsafe {
        let mut best: Option<(i32, String)> = None;
        let mut i = 0u32;
        loop {
            let mut dd = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            if !EnumDisplayDevicesW(None, i, &mut dd, 0).as_bool() {
                break;
            }
            i += 1;
            let len = dd
                .DeviceString
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(dd.DeviceString.len());
            let raw = String::from_utf16_lossy(&dd.DeviceString[..len])
                .trim()
                .to_string();
            if raw.is_empty() {
                continue;
            }
            let up = raw.to_ascii_uppercase();
            if up.contains("VIRTUAL") || up.contains("BASIC DISPLAY") {
                continue;
            }
            let score = if up.contains("NVIDIA") || up.contains("RTX") || up.contains("GTX") {
                30
            } else if up.contains("RADEON") || up.contains("AMD") {
                25
            } else if up.contains("ARC") {
                20
            } else {
                10
            };
            let cleaned = raw
                .strip_prefix("NVIDIA GeForce ")
                .or_else(|| raw.strip_prefix("AMD "))
                .or_else(|| raw.strip_prefix("Intel(R) "))
                .unwrap_or(&raw)
                .to_string();
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((score, cleaned));
            }
        }
        best.map(|(_, n)| n).unwrap_or_else(|| "GPU".to_string())
    }
}

fn read_primary_display() -> String {
    unsafe {
        let mut dm = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
            format!(
                "{}x{} @ {} Hz ({} bpp)",
                dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency, dm.dmBitsPerPel
            )
        } else {
            "Unavailable".to_string()
        }
    }
}

fn read_power_summary() -> String {
    let mut sps = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut sps).is_ok() {
            let ac = match sps.ACLineStatus {
                0 => "On Battery",
                1 => "AC Power",
                _ => "Unknown",
            };
            if sps.BatteryLifePercent <= 100 {
                return format!("{ac} ({}%)", sps.BatteryLifePercent);
            }
            return ac.to_string();
        }
    }
    "Unknown".to_string()
}

fn system_dll_status(name: &str) -> &'static str {
    let sys = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let p = sys.join("System32").join(name);
    if p.is_file() {
        "Present"
    } else {
        "Missing"
    }
}

fn check_presentmon_integrity() -> (String, bool, bool) {
    let Some(pm) = find_presentmon_exe() else {
        return ("MISSING next to flick.exe".to_string(), false, false);
    };
    match verify_sha256(&pm, EXPECTED_PRESENTMON_SHA256) {
        Ok(_) => (
            format!(
                "VERIFIED (SHA-256 matches {}...)",
                &EXPECTED_PRESENTMON_SHA256[..16]
            ),
            true,
            true,
        ),
        Err(e) => (format!("MISMATCH / ERROR: {e}"), true, false),
    }
}

fn opt_f32(v: Option<f32>, unit: &str) -> String {
    match v {
        Some(x) => format!("{x:.1}{unit}"),
        None => "--".to_string(),
    }
}

fn opt_u32(v: Option<u32>, unit: &str) -> String {
    match v {
        Some(x) => format!("{x}{unit}"),
        None => "--".to_string(),
    }
}

pub fn build_diagnostic_report(
    app_version: &str,
    cfg: &FlickConfig,
    autostart_on: bool,
    rt: &RuntimeDiagnostics,
) -> String {
    let os_ver = read_windows_version();
    let (is_admin, in_plu) = check_group_memberships();
    let display = read_primary_display();
    let power = read_power_summary();
    let on_battery = is_on_battery();
    let (pm_state, pm_found, pm_verified) = check_presentmon_integrity();
    let nvml = system_dll_status("nvml.dll");
    let nvapi = system_dll_status("nvapi64.dll");
    let adl = system_dll_status("atiadlxx.dll");
    let igcl = system_dll_status("ControlLib.dll");

    let mut fixes: Vec<String> = Vec::new();
    if !pm_found {
        fixes.push("- PresentMon binary is missing. Reinstall using FLICK setup or copy PresentMon-2.6.1-x64.exe next to flick.exe.".into());
    } else if !pm_verified {
        fixes.push("- PresentMon SHA-256 verification failed. Re-download the official release package and verify SHA256SUMS.txt.".into());
    }
    if !is_admin && !in_plu {
        fixes.push("- ETW permission missing: run PowerShell as Administrator once ->  net localgroup \"Performance Log Users\" \"$env:USERNAME\" /add  -> sign out & back in.".into());
    }
    if rt.fps_status.starts_with("Blocked:") {
        fixes.push(format!(
            "- FPS collector reported an error: {}",
            rt.fps_status
        ));
    }
    if cfg.avoid_dgpu_on_battery && on_battery {
        fixes.push("- Laptop is on battery with Battery Guard enabled, so GPU Temp is paused. Plug in AC power or disable Battery Guard in General.".into());
    }
    if nvml == "Missing" {
        fixes.push("- nvml.dll not found in System32 (non-NVIDIA GPU or missing driver). GPU Temp via NVML is currently NVIDIA-only (AMD/Intel planned).".into());
    }
    if fixes.is_empty() {
        fixes.push("- No configuration blockers detected. Launch a DX11/DX12/Vulkan game in Borderless Fullscreen to verify live FPS.".into());
    }

    let s = &rt.snapshot;
    let raw_se = if rt.fps_raw_stderr.trim().is_empty() {
        "(empty)".to_string()
    } else {
        redact_user_paths(rt.fps_raw_stderr.trim())
    };

    // Keep PWSTR unused warning silent if not needed here
    let _ = std::mem::size_of::<PWSTR>();

    let raw = format!(
        "=== FLICK {app_version} Local Diagnostic Report ===\n\
         Privacy: Local-only file. Usernames and %USERPROFILE% paths are redacted.\n\n\
         [1. Environment]\n\
         OS:               {os_ver}\n\
         Primary Display:  {display}\n\
         Power:            {power}\n\
         Admin Token:      {is_admin}\n\
         Perf Log Users:   {in_plu}\n\n\
         [2. Configuration]\n\
         Profile:          {:?}\n\
         Layout:           {:?} (Inline Preset: {:?})\n\
         Anchor:           {:?} (mx={} DIP, my={} DIP)\n\
         Update Hz:        {} Hz | Scale: {}% | Backdrop: {}%\n\
         Visible Metrics:  {:?}\n\
         Auto Start:       {autostart_on} | Battery Guard: {}\n\n\
         [3. Integrity & GPU Backends]\n\
         PresentMon:       {pm_state}\n\
         SHA-256 Pin:      {EXPECTED_PRESENTMON_SHA256}\n\
         System32 nvml:    {nvml}\n\
         System32 nvapi64: {nvapi}\n\
         System32 atiadl:  {adl}\n\
         System32 igcl:    {igcl}\n\n\
         [4. Live Telemetry State]\n\
         FPS Status:       {}\n\
         GPU Status:       {}\n\
         Active Target:    {}\n\
         Target PID:       {}\n\
         Snapshot FPS:     {} | 1% Low: {} | Frame: {} | P99: {}\n\
         Snapshot GPU:     {} | Temp: {} | Clock: {} | Power: {}\n\
         Snapshot CPU/RAM: {} | RAM: {} / {}\n\
         Latencies (ms):   GPU={} | Render={} | Display={}\n\n\
         [5. Raw PresentMon Stderr]\n\
         {raw_se}\n\n\
         [6. Recommended Fixes]\n\
         {}\n",
        cfg.profile,
        cfg.layout,
        cfg.inline_preset,
        cfg.anchor,
        cfg.margin_x_dip,
        cfg.margin_y_dip,
        cfg.update_hz,
        cfg.scale_pct,
        cfg.inline_bg_opacity_pct,
        cfg.visible_metrics,
        cfg.avoid_dgpu_on_battery,
        rt.fps_status,
        rt.gpu_status,
        if rt.active_game.is_empty() {
            "none"
        } else {
            &rt.active_game
        },
        opt_u32(s.target_pid, ""),
        opt_f32(s.fps_avg, ""),
        opt_f32(s.fps_1p_low, ""),
        opt_f32(s.frametime_ms, " ms"),
        opt_f32(s.p99_frametime_ms, " ms"),
        opt_f32(s.gpu_pct, "%"),
        opt_u32(s.gpu_temp_c, "°C"),
        opt_u32(s.gpu_clock_mhz, " MHz"),
        opt_f32(s.gpu_power_w, " W"),
        opt_f32(s.cpu_pct, "%"),
        opt_f32(s.ram_used_gb, " GB"),
        opt_f32(s.ram_total_gb, " GB"),
        opt_f32(s.gpu_latency_ms, ""),
        opt_f32(s.render_latency_ms, ""),
        opt_f32(s.display_latency_ms, ""),
        fixes.join("\n"),
    );
    redact_user_paths(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_replaces_user_env_values() {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let sample = format!(r"{profile}\AppData\Local\FLICK\flick.exe");
            let redacted = redact_user_paths(&sample);
            assert!(!redacted.contains(&profile));
            assert!(redacted.contains("%USERPROFILE%"));
        }
    }
}
