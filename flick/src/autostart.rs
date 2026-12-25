use windows::core::w;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};

const RUN_KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: windows::core::PCWSTR = w!("FLICK");

pub fn is_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, Some(0), KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let mut data_len = 0u32;
        let ok = RegQueryValueExW(hkey, VALUE_NAME, None, None, None, Some(&mut data_len)).is_ok()
            && data_len > 0;
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn set_enabled(enable: bool) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, Some(0), KEY_WRITE, &mut hkey)
            .ok()
            .map_err(|e| format!("open HKCU Run key: {e}"))?;

        let result = if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = format!("\"{}\" --silent", exe.display());
            let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            RegSetValueExW(hkey, VALUE_NAME, Some(0), REG_SZ, Some(bytes))
                .ok()
                .map_err(|e| format!("set Run value: {e}"))
        } else {
            // Treat missing value as already disabled (idempotent).
            let _ = RegDeleteValueW(hkey, VALUE_NAME);
            Ok(())
        };

        let _ = RegCloseKey(hkey);
        result
    }
}
