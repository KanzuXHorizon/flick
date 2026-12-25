use crate::metrics::{LayoutPreset, ResourceProfile};
use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, POINT};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    LoadImageW, SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RETURNCMD, WM_APP,
};

pub const WM_TRAY_CALLBACK: u32 = WM_APP + 10;

pub const TRAY_CMD_TOGGLE: u32 = 1001;
pub const TRAY_CMD_PANEL: u32 = 1002;
pub const TRAY_CMD_MOVE: u32 = 1003;
pub const TRAY_CMD_LAYOUT_INL: u32 = 1010;
pub const TRAY_CMD_LAYOUT_MIN: u32 = 1011;
pub const TRAY_CMD_LAYOUT_CMP: u32 = 1012;
pub const TRAY_CMD_LAYOUT_VRT: u32 = 1013;
pub const TRAY_CMD_PROF_LITE: u32 = 1021;
pub const TRAY_CMD_PROF_BAL: u32 = 1022;
pub const TRAY_CMD_PROF_ADV: u32 = 1023;
pub const TRAY_CMD_EXIT: u32 = 1099;

pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    added: bool,
}

fn create_flick_icon() -> HICON {
    // 16x16 FLICK Lime rounded badge with slanted geometric speed-F symbol (#0B0D10).
    const N: usize = 16;
    let mut color = [0u32; N * N];
    let mask = [0u8; N * 2];
    let poly: [(f32, f32); 10] = [
        (31.0, 18.0),
        (77.0, 18.0),
        (72.0, 35.0),
        (46.0, 35.0),
        (42.5, 47.0),
        (66.0, 47.0),
        (61.5, 62.0),
        (38.0, 62.0),
        (32.5, 82.0),
        (16.0, 82.0),
    ];
    let inside = |px: f32, py: f32| -> bool {
        let mut hit = false;
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (xi, yi) = poly[i];
            let (xj, yj) = poly[j];
            if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi + 1e-6) + xi) {
                hit = !hit;
            }
            j = i;
        }
        hit
    };
    for y in 0..N {
        for x in 0..N {
            let corner = (x == 0 || x == 15) && (y == 0 || y == 15);
            if corner {
                color[y * N + x] = 0x0000_0000;
                continue;
            }
            let nx = ((x as f32 + 0.5) / N as f32) * 100.0;
            let ny = ((y as f32 + 0.5) / N as f32) * 100.0;
            color[y * N + x] = if inside(nx, ny) {
                0xFF0B_0D10
            } else {
                0xFFC7_EF99
            };
        }
    }
    unsafe {
        let hbm_color: HBITMAP = CreateBitmap(
            N as i32,
            N as i32,
            1,
            32,
            Some(color.as_ptr() as *const c_void),
        );
        let hbm_mask: HBITMAP = CreateBitmap(
            N as i32,
            N as i32,
            1,
            1,
            Some(mask.as_ptr() as *const c_void),
        );
        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&ii).unwrap_or_default();
        let _ = DeleteObject(hbm_color.into());
        let _ = DeleteObject(hbm_mask.into());
        icon
    }
}

fn check_flag(active: bool) -> windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS {
    if active {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING | MF_UNCHECKED
    }
}

impl TrayIcon {
    pub fn add(hwnd: HWND) -> Self {
        // Load embedded multi-res flick.ico (ID 1) so Tray, Taskbar, Alt+Tab, and Explorer match 100%.
        let hicon = unsafe {
            let hinst: Option<HINSTANCE> = GetModuleHandleW(None).ok().map(Into::into);
            LoadImageW(
                hinst,
                PCWSTR(1 as *const u16),
                IMAGE_ICON,
                16,
                16,
                LR_DEFAULTCOLOR,
            )
            .map(|h| HICON(h.0))
            .unwrap_or_else(|_| create_flick_icon())
        };
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_CALLBACK,
            hIcon: hicon,
            ..Default::default()
        };
        let tip = "FLICK — Performance Overlay (double-click to configure)";
        for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dst = src;
        }
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        Self { hwnd, hicon, added }
    }

    pub fn show_menu(&self, visible: bool, layout: LayoutPreset, profile: ResourceProfile) -> u32 {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return 0;
            };
            let Ok(sub_layout) = CreatePopupMenu() else {
                let _ = DestroyMenu(menu);
                return 0;
            };
            let Ok(sub_prof) = CreatePopupMenu() else {
                let _ = DestroyMenu(sub_layout);
                let _ = DestroyMenu(menu);
                return 0;
            };

            let _ = AppendMenuW(
                sub_layout,
                check_flag(layout == LayoutPreset::Inline),
                TRAY_CMD_LAYOUT_INL as usize,
                w!("Inline (Single line)"),
            );
            let _ = AppendMenuW(
                sub_layout,
                check_flag(layout == LayoutPreset::Minimal),
                TRAY_CMD_LAYOUT_MIN as usize,
                w!("Minimal (FPS + Frame)"),
            );
            let _ = AppendMenuW(
                sub_layout,
                check_flag(layout == LayoutPreset::Compact),
                TRAY_CMD_LAYOUT_CMP as usize,
                w!("Compact (HUD bar)"),
            );
            let _ = AppendMenuW(
                sub_layout,
                check_flag(layout == LayoutPreset::Vertical),
                TRAY_CMD_LAYOUT_VRT as usize,
                w!("Vertical (Detailed card)"),
            );

            let _ = AppendMenuW(
                sub_prof,
                check_flag(profile == ResourceProfile::Lite),
                TRAY_CMD_PROF_LITE as usize,
                w!("Lite (Win32)"),
            );
            let _ = AppendMenuW(
                sub_prof,
                check_flag(profile == ResourceProfile::Balanced),
                TRAY_CMD_PROF_BAL as usize,
                w!("Balanced (PDH + PresentMon)"),
            );
            let _ = AppendMenuW(
                sub_prof,
                check_flag(profile == ResourceProfile::Advanced),
                TRAY_CMD_PROF_ADV as usize,
                w!("Advanced (+NVML sensors)"),
            );

            let _ = AppendMenuW(
                menu,
                MF_STRING,
                TRAY_CMD_PANEL as usize,
                w!("Open Control Center\tDouble-click"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(
                menu,
                check_flag(visible),
                TRAY_CMD_TOGGLE as usize,
                w!("HUD Visibility"),
            );
            let _ = AppendMenuW(menu, MF_POPUP, sub_layout.0 as usize, w!("HUD Layout"));
            let _ = AppendMenuW(
                menu,
                MF_POPUP,
                sub_prof.0 as usize,
                w!("Performance Profile"),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                TRAY_CMD_MOVE as usize,
                w!("Move / Snap HUD"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, TRAY_CMD_EXIT as usize, w!("Exit FLICK"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                Some(0),
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu); // also destroys attached submenus
            cmd.0 as u32
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            if self.added {
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: 1,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if !self.hicon.is_invalid() {
                let _ = DestroyIcon(self.hicon);
            }
        }
    }
}
