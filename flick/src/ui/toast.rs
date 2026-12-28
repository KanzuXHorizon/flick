use std::ffi::c_void;
use std::ptr;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GetDC,
    GetMonitorInfoW, GetTextExtentPoint32W, MonitorFromWindow, ReleaseDC, SelectObject, SetBkMode,
    SetTextColor, TextOutW, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, DIB_RGB_COLORS, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION,
    FONT_QUALITY, HBITMAP, HDC, HFONT, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, KillTimer, RegisterClassW,
    SetTimer, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST, SW_HIDE, SW_SHOWNA, ULW_ALPHA,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const TIMER_HIDE_ID: usize = 91;
const COL_BG_RGB: (f32, f32, f32) = (18.0, 20.0, 23.0); // #121417
const COL_BORDER_RGB: (f32, f32, f32) = (46.0, 54.0, 66.0);
const COL_LIME_RGB: u32 = 0xC7EF99;
const COL_AMBER_RGB: u32 = 0xF59E0B;
const COL_TEXT_RGB: u32 = 0xEDF1F5;
const COL_MUTED_RGB: u32 = 0x9CA7B4;

unsafe extern "system" fn toast_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_TIMER && wparam.0 == TIMER_HIDE_ID {
        let _ = KillTimer(Some(hwnd), TIMER_HIDE_ID);
        let _ = ShowWindow(hwnd, SW_HIDE);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Minimal RTX-style notification toast.
/// Click-through, no-activate, grayscale AA text, auto-hides after 3.5s via Win32 timer.
pub struct ToastWindow {
    hwnd: HWND,
    screen_dc: HDC,
    mem_dc: HDC,
    scratch_dc: HDC,
    font_title: HFONT,
    font_sub: HFONT,
    dpi_scale: f32,
}

impl ToastWindow {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
            let class_name = w!("FlickToastWindow");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(toast_wnd_proc),
                hInstance: hinst,
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW,
                class_name,
                w!("FLICK Toast"),
                WS_POPUP,
                0,
                0,
                280,
                56,
                None,
                None,
                Some(hinst),
                None,
            )?;

            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
            let s = dpi / 96.0;
            let font_title = CreateFontW(
                -(13.0 * s).round() as i32,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                FONT_CHARSET(1),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(5),
                0,
                w!("Segoe UI"),
            );
            let font_sub = CreateFontW(
                -(11.5 * s).round() as i32,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                FONT_CHARSET(1),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(5),
                0,
                w!("Segoe UI"),
            );

            let screen_dc = GetDC(None);
            Ok(Self {
                hwnd,
                screen_dc,
                mem_dc: CreateCompatibleDC(Some(screen_dc)),
                scratch_dc: CreateCompatibleDC(Some(screen_dc)),
                font_title,
                font_sub,
                dpi_scale: s,
            })
        }
    }

    pub fn show(&self, title: &str, subtitle: &str, is_warning: bool) {
        let s = self.dpi_scale;
        let px = |v: f32| (v * s).round() as i32;
        let accent = if is_warning {
            COL_AMBER_RGB
        } else {
            COL_LIME_RGB
        };

        unsafe {
            let tw = self.measure_str(self.font_title, title);
            let sw = self.measure_str(self.font_sub, subtitle);
            let w = (tw.max(sw) + px(48.0)).clamp(px(230.0), px(420.0));
            let h = px(54.0);
            let r = px(10.0) as f32;

            let (hbmp, old_bmp, bits) = match create_dib(self.mem_dc, w, h) {
                Ok(v) => v,
                Err(_) => return,
            };
            let pixels = std::slice::from_raw_parts_mut(bits, (w * h) as usize);

            // Rounded graphite card with subtle border and left accent pill.
            for py in 0..h {
                for pxx in 0..w {
                    let dx = if pxx < r as i32 {
                        r - pxx as f32 - 0.5
                    } else if pxx >= w - r as i32 {
                        pxx as f32 - (w as f32 - r) + 0.5
                    } else {
                        0.0
                    };
                    let dy = if py < r as i32 {
                        r - py as f32 - 0.5
                    } else if py >= h - r as i32 {
                        py as f32 - (h as f32 - r) + 0.5
                    } else {
                        0.0
                    };
                    let dist = (dx * dx + dy * dy).sqrt();
                    let cov = (r + 0.5 - dist).clamp(0.0, 1.0);
                    if cov <= 0.0 {
                        pixels[(py * w + pxx) as usize] = 0;
                        continue;
                    }
                    let is_border =
                        dist >= r - 1.2 || py == 0 || py == h - 1 || pxx == 0 || pxx == w - 1;
                    let (cr, cg, cb) = if is_border {
                        COL_BORDER_RGB
                    } else {
                        COL_BG_RGB
                    };
                    let a = 0.94 * cov;
                    let ar = (cr * a).round() as u32;
                    let ag = (cg * a).round() as u32;
                    let ab = (cb * a).round() as u32;
                    let aa = (a * 255.0).round() as u32;
                    pixels[(py * w + pxx) as usize] = (aa << 24) | (ar << 16) | (ag << 8) | ab;
                }
            }

            // Accent vertical bar on left.
            let bar_x = px(12.0);
            let bar_w = px(3.0).max(2);
            let bar_y0 = px(11.0);
            let bar_y1 = h - px(11.0);
            let bar_argb = 0xFF00_0000 | accent;
            for py in bar_y0..bar_y1 {
                for pxx in bar_x..(bar_x + bar_w) {
                    if pxx < w {
                        pixels[(py * w + pxx) as usize] = bar_argb;
                    }
                }
            }

            if let Ok((sbmp, sold, sbits)) = create_dib(self.scratch_dc, w, h) {
                let sc_slice = std::slice::from_raw_parts_mut(sbits, (w * h) as usize);
                draw_aa_text(
                    self.scratch_dc,
                    sc_slice,
                    pixels,
                    w,
                    h,
                    self.font_title,
                    COL_TEXT_RGB,
                    px(24.0),
                    px(10.0),
                    title,
                );
                draw_aa_text(
                    self.scratch_dc,
                    sc_slice,
                    pixels,
                    w,
                    h,
                    self.font_sub,
                    if is_warning { accent } else { COL_MUTED_RGB },
                    px(24.0),
                    px(29.0),
                    subtitle,
                );
                SelectObject(self.scratch_dc, sold);
                let _ = DeleteObject(sbmp.into());
            }

            // Show toast on the monitor containing the active game/foreground window (fixes multi-monitor!).
            let fg = GetForegroundWindow();
            let anchor_hwnd = if !fg.is_invalid() { fg } else { self.hwnd };
            let mon = MonitorFromWindow(anchor_hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (dx, dy) = if GetMonitorInfoW(mon, &mut mi).as_bool() {
                // Upper-right side (~1/3 from top = ~2/3 height from bottom), clear of top HUD & bottom corners.
                let work_h = (mi.rcWork.bottom - mi.rcWork.top).max(200);
                let top_y = mi.rcWork.top + (work_h / 3) - (h / 2);
                let safe_y = top_y.clamp(mi.rcWork.top + px(56.0), mi.rcWork.bottom - h - px(24.0));
                (mi.rcWork.right - w - px(16.0), safe_y)
            } else {
                (24, 240)
            };

            let dst_pt = POINT { x: dx, y: dy };
            let src_pt = POINT { x: 0, y: 0 };
            let sz = SIZE { cx: w, cy: h };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                Some(self.screen_dc),
                Some(&dst_pt),
                Some(&sz),
                Some(self.mem_dc),
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                dx,
                dy,
                w,
                h,
                windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
            );
            let _ = SetTimer(Some(self.hwnd), TIMER_HIDE_ID, 3500, None);

            SelectObject(self.mem_dc, old_bmp);
            let _ = DeleteObject(hbmp.into());
        }
    }

    unsafe fn measure_str(&self, font: HFONT, s: &str) -> i32 {
        let wide: Vec<u16> = s.encode_utf16().collect();
        let old = SelectObject(self.mem_dc, font.into());
        let mut sz = SIZE::default();
        let _ = GetTextExtentPoint32W(self.mem_dc, &wide, &mut sz);
        SelectObject(self.mem_dc, old);
        sz.cx
    }
}

unsafe fn create_dib(
    dc: HDC,
    w: i32,
    h: i32,
) -> windows::core::Result<(HBITMAP, HGDIOBJ, *mut u32)> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = ptr::null_mut();
    let hbmp = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
    let old = SelectObject(dc, hbmp.into());
    Ok((hbmp, old, bits as *mut u32))
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_aa_text(
    scratch_dc: HDC,
    sc_slice: &mut [u32],
    dst_slice: &mut [u32],
    w: i32,
    h: i32,
    font: HFONT,
    color_rgb: u32,
    dst_x: i32,
    dst_y: i32,
    s: &str,
) {
    if s.is_empty() {
        return;
    }
    sc_slice.fill(0);
    SetBkMode(scratch_dc, TRANSPARENT);
    let old = SelectObject(scratch_dc, font.into());
    SetTextColor(scratch_dc, COLORREF(0x00FF_FFFF));
    let wide: Vec<u16> = s.encode_utf16().collect();
    let _ = TextOutW(scratch_dc, 0, 0, &wide);
    SelectObject(scratch_dc, old);

    let sr = ((color_rgb >> 16) & 0xFF) as f32 / 255.0;
    let sg = ((color_rgb >> 8) & 0xFF) as f32 / 255.0;
    let sb = (color_rgb & 0xFF) as f32 / 255.0;

    for row in 0..h {
        let py = dst_y + row;
        if py < 0 || py >= h {
            continue;
        }
        let srow = (row * w) as usize;
        let drow = (py * w) as usize;
        for col in 0..w {
            let px = dst_x + col;
            if px < 0 || px >= w {
                continue;
            }
            let mask = sc_slice[srow + col as usize];
            let lum = ((mask >> 16) & 0xFF)
                .max((mask >> 8) & 0xFF)
                .max(mask & 0xFF);
            if lum == 0 {
                continue;
            }
            let sa = lum as f32 / 255.0;
            let inv = 1.0 - sa;
            let d = dst_slice[drow + px as usize];
            let da = ((d >> 24) & 0xFF) as f32 / 255.0;
            let dr = ((d >> 16) & 0xFF) as f32 / 255.0;
            let dg = ((d >> 8) & 0xFF) as f32 / 255.0;
            let db = (d & 0xFF) as f32 / 255.0;
            let oa = (sa + da * inv).clamp(0.0, 1.0);
            let or = ((sr * sa + dr * inv) * 255.0).round().min(255.0) as u32;
            let og = ((sg * sa + dg * inv) * 255.0).round().min(255.0) as u32;
            let ob = ((sb * sa + db * inv) * 255.0).round().min(255.0) as u32;
            let oa_u = (oa * 255.0).round().min(255.0) as u32;
            dst_slice[drow + px as usize] = (oa_u << 24) | (or << 16) | (og << 8) | ob;
        }
    }
}

impl Drop for ToastWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_HIDE_ID);
            let _ = DeleteObject(self.font_title.into());
            let _ = DeleteObject(self.font_sub.into());
            let _ = DeleteDC(self.scratch_dc);
            let _ = DeleteDC(self.mem_dc);
            let _ = ReleaseDC(None, self.screen_dc);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
