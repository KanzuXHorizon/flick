#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const APP_VERSION: &str = "1.0.0-rc.1";

const PAYLOAD_FLICK: &[u8] = include_bytes!("../../dist/flick.exe");
const PAYLOAD_PM: &[u8] = include_bytes!("../../dist/PresentMon-2.6.1-x64.exe");
const PAYLOAD_README: &[u8] = include_bytes!("../../dist/README.md");
const PAYLOAD_SECURITY: &[u8] = include_bytes!("../../dist/SECURITY.md");
const PAYLOAD_NOTICES: &[u8] = include_bytes!("../../dist/THIRD_PARTY_NOTICES.md");
const PAYLOAD_CHANGELOG: &[u8] = include_bytes!("../../dist/CHANGELOG.md");

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn msgbox(title: &str, text: &str, flags: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) -> bool {
    let wt = to_wide(title);
    let wb = to_wide(text);
    unsafe { MessageBoxW(None, PCWSTR(wb.as_ptr()), PCWSTR(wt.as_ptr()), flags) == IDYES }
}

fn install_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("FLICK")
}

fn shortcut_path() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join(r"Microsoft\Windows\Start Menu\Programs\FLICK.lnk")
}

fn settings_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("flick")
}

fn stop_running() {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "flick.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "PresentMon-2.6.1-x64.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    std::thread::sleep(std::time::Duration::from_millis(300));
}

unsafe fn reg_set_sz(hkey: HKEY, name: &str, val: &str) {
    let wn = to_wide(name);
    let wv = to_wide(val);
    let bytes = std::slice::from_raw_parts(wv.as_ptr() as *const u8, wv.len() * 2);
    let _ = RegSetValueExW(hkey, PCWSTR(wn.as_ptr()), Some(0), REG_SZ, Some(bytes));
}

unsafe fn reg_set_dword(hkey: HKEY, name: &str, val: u32) {
    let wn = to_wide(name);
    let bytes = val.to_le_bytes();
    let _ = RegSetValueExW(hkey, PCWSTR(wn.as_ptr()), Some(0), REG_DWORD, Some(&bytes));
}

fn set_autostart(exe: &Path) {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            Some(0),
            KEY_WRITE,
            &mut hkey,
        )
        .is_ok()
        {
            let cmd = format!("\"{}\" --silent", exe.display());
            reg_set_sz(hkey, "FLICK", &cmd);
            let _ = RegCloseKey(hkey);
        }
    }
}

fn register_uninstall(dir: &Path, exe: &Path, uninst: &Path) {
    unsafe {
        let mut hkey = HKEY::default();
        let sub = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FLICK");
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub,
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_ok()
        {
            reg_set_sz(hkey, "DisplayName", "FLICK");
            reg_set_sz(hkey, "DisplayVersion", APP_VERSION);
            reg_set_sz(hkey, "Publisher", "FLICK Project");
            reg_set_sz(hkey, "DisplayIcon", &format!("{},0", exe.display()));
            reg_set_sz(hkey, "InstallLocation", &dir.to_string_lossy());
            reg_set_sz(
                hkey,
                "UninstallString",
                &format!("\"{}\" --uninstall", uninst.display()),
            );
            reg_set_dword(hkey, "NoModify", 1);
            reg_set_dword(hkey, "NoRepair", 1);
            reg_set_dword(hkey, "EstimatedSize", 1700);
            let _ = RegCloseKey(hkey);
        }
    }
}

fn create_shortcut(exe: &Path) {
    let lnk = shortcut_path();
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.IconLocation = '{},0'; $s.Description = 'FLICK - Performance Overlay'; $s.Save()",
        lnk.to_string_lossy().replace('\'', "''"),
        exe.to_string_lossy().replace('\'', "''"),
        exe.parent().unwrap_or(Path::new(".")).to_string_lossy().replace('\'', "''"),
        exe.to_string_lossy().replace('\'', "''"),
    );
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn do_install(silent: bool) {
    stop_running();
    let dir = install_dir();
    if let Err(e) = fs::create_dir_all(&dir) {
        if !silent {
            msgbox("FLICK Setup", &format!("Failed to create install folder:\n{e}"), MB_OK);
        }
        return;
    }

    let files: [(&str, &[u8]); 6] = [
        ("flick.exe", PAYLOAD_FLICK),
        ("PresentMon-2.6.1-x64.exe", PAYLOAD_PM),
        ("README.md", PAYLOAD_README),
        ("SECURITY.md", PAYLOAD_SECURITY),
        ("THIRD_PARTY_NOTICES.md", PAYLOAD_NOTICES),
        ("CHANGELOG.md", PAYLOAD_CHANGELOG),
    ];
    for (name, bytes) in files {
        let _ = fs::write(dir.join(name), bytes);
    }

    let uninst = dir.join("uninstall.exe");
    if let Ok(me) = std::env::current_exe() {
        let _ = fs::copy(me, &uninst);
    }

    let exe = dir.join("flick.exe");
    register_uninstall(&dir, &exe, &uninst);
    create_shortcut(&exe);

    if !silent {
        let enable_auto = msgbox(
            "FLICK Setup Complete",
            &format!(
                "FLICK {APP_VERSION} has been installed to:\n{}\n\nEnable Start with Windows? (FLICK will launch now either way.)",
                dir.display()
            ),
            MB_YESNO | MB_ICONQUESTION,
        );
        if enable_auto {
            set_autostart(&exe);
        }
        let _ = Command::new(&exe).current_dir(&dir).spawn();
    }
}

fn do_uninstall(silent: bool) {
    stop_running();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            Some(0),
            KEY_WRITE,
            &mut hkey,
        )
        .is_ok()
        {
            let _ = RegDeleteValueW(hkey, w!("FLICK"));
            let _ = RegCloseKey(hkey);
        }
        let _ = RegDeleteTreeW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FLICK"),
        );
    }
    let _ = fs::remove_file(shortcut_path());

    let remove_settings = if silent {
        false
    } else {
        msgbox(
            "Uninstall FLICK",
            "Also remove saved settings in %APPDATA%\\flick?",
            MB_YESNO | MB_ICONQUESTION,
        )
    };
    if remove_settings {
        let _ = fs::remove_dir_all(settings_dir());
    }

    let dir = install_dir();
    if silent {
        let _ = fs::remove_dir_all(&dir);
    } else {
        let cmd = format!("ping 127.0.0.1 -n 2 >nul & rmdir /s /q \"{}\"", dir.display());
        let _ = Command::new("cmd")
            .args(["/C", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        msgbox(
            "FLICK Uninstalled",
            "FLICK has been removed from your account.",
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--silent-uninstall") {
        do_uninstall(true);
    } else if args.iter().any(|a| a == "--uninstall") {
        do_uninstall(false);
    } else if args.iter().any(|a| a == "--silent-install") {
        do_install(true);
    } else {
        do_install(false);
    }
}
