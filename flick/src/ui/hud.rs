use crate::config::FlickConfig;
use crate::metrics::{HudSnapshot, LayoutPreset, MetricId};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use windows::core::w;
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GetDC,
    GetMonitorInfoW, GetTextExtentPoint32W, MonitorFromWindow, ReleaseDC, SelectObject, SetBkMode,
    SetTextColor, TextOutW, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, DIB_RGB_COLORS, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION,
    FONT_QUALITY, HBITMAP, HDC, HFONT, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, PostMessageW, RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    UpdateLayeredWindow, GWL_EXSTYLE, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNA, ULW_ALPHA, WM_DESTROY,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

pub const WM_TRAY_SHOW_MENU: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 11;
pub const WM_TRAY_OPEN_PANEL: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 12;
pub const WM_TRAY_RECREATE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 13;

static TASKBAR_CREATED_MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

// FLICK P3.5 Design Tokens
const COL_BG_RGB: (f32, f32, f32) = (18.0, 20.0, 23.0); // #121417
const COL_DIVIDER: u32 = 0xFF2B_3139;
const COL_TRACK: u32 = 0xFF20_252B;
const COL_LIME_ARGB: u32 = 0xFFC7_EF99;
const COL_LIME_RGB: u32 = 0xC7EF99;
const COL_TEXT_RGB: u32 = 0xEDF1F5;
const COL_MUTED_RGB: u32 = 0x929EAA;
const COL_UNAVAIL_RGB: u32 = 0x64707D;

static HUD_HWND_GLOBAL: AtomicIsize = AtomicIsize::new(0);
static DRAG_ACTIVE: AtomicBool = AtomicBool::new(false);
static DRAGGING: AtomicBool = AtomicBool::new(false);
static DRAG_OFFSET_X: AtomicI32 = AtomicI32::new(0);
static DRAG_OFFSET_Y: AtomicI32 = AtomicI32::new(0);
static LAST_POS_VALID: AtomicBool = AtomicBool::new(false);
static LAST_POS_X: AtomicI32 = AtomicI32::new(0);
static LAST_POS_Y: AtomicI32 = AtomicI32::new(0);

fn rgb_to_bgr(rgb: u32) -> COLORREF {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    COLORREF((b << 16) | (g << 8) | r)
}

fn fill_rect_argb(
    pixels: &mut [u32],
    buf_w: i32,
    buf_h: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    argb: u32,
) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(buf_w);
    let y1 = (y + h).min(buf_h);
    for py in y0..y1 {
        let row = (py * buf_w) as usize;
        for px in x0..x1 {
            pixels[row + px as usize] = argb;
        }
    }
}

unsafe extern "system" fn fg_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_obj: i32,
    _id_child: i32,
    _tid: u32,
    _time: u32,
) {
    let raw = HUD_HWND_GLOBAL.load(Ordering::Relaxed);
    if raw != 0 {
        let h = HWND(raw as *mut c_void);
        let _ = SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        m if m != 0 && m == TASKBAR_CREATED_MSG.load(Ordering::Relaxed) => {
            let _ = PostMessageW(Some(hwnd), WM_TRAY_RECREATE, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        m if m == crate::ui::tray::WM_TRAY_CALLBACK => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == 0x0205 /* WM_RBUTTONUP */ || ev == 0x007B
            /* WM_CONTEXTMENU */
            {
                let _ = PostMessageW(Some(hwnd), WM_TRAY_SHOW_MENU, WPARAM(0), LPARAM(0));
            } else if ev == 0x0203
            /* WM_LBUTTONDBLCLK */
            {
                let _ = PostMessageW(Some(hwnd), WM_TRAY_OPEN_PANEL, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN if DRAG_ACTIVE.load(Ordering::Relaxed) => {
            let cx = (lparam.0 & 0xFFFF) as i16 as i32;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            DRAGGING.store(true, Ordering::Relaxed);
            DRAG_OFFSET_X.store(cx, Ordering::Relaxed);
            DRAG_OFFSET_Y.store(cy, Ordering::Relaxed);
            SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE if DRAGGING.load(Ordering::Relaxed) => {
            let mut wr = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);
            let cx = (lparam.0 & 0xFFFF) as i16 as i32;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut nx = wr.left + cx - DRAG_OFFSET_X.load(Ordering::Relaxed);
            let mut ny = wr.top + cy - DRAG_OFFSET_Y.load(Ordering::Relaxed);

            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            let ww = wr.right - wr.left;
            let wh = wr.bottom - wr.top;
            if nx.abs() < 16 {
                nx = 0;
            }
            if ny.abs() < 16 {
                ny = 0;
            }
            if (nx + ww - sw).abs() < 16 {
                nx = sw - ww;
            }
            if (ny + wh - sh).abs() < 16 {
                ny = sh - wh;
            }

            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                nx,
                ny,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
            LAST_POS_X.store(nx, Ordering::Relaxed);
            LAST_POS_Y.store(ny, Ordering::Relaxed);
            LAST_POS_VALID.store(true, Ordering::Release);
            LRESULT(0)
        }
        WM_LBUTTONUP if DRAGGING.load(Ordering::Relaxed) => {
            DRAGGING.store(false, Ordering::Relaxed);
            let _ = ReleaseCapture();
            LRESULT(0)
        }
        WM_DESTROY => {
            HUD_HWND_GLOBAL.store(0, Ordering::Relaxed);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

enum InlineRun {
    Hairline,
    Text(String, u32, bool),
}

pub struct HudWindow {
    pub hwnd: HWND,
    screen_dc: HDC,
    mem_dc: HDC,
    hbmp: HBITMAP,
    old_bmp: HGDIOBJ,
    bits: *mut u32,
    font_hero: HFONT,
    font_val: HFONT,
    font_label: HFONT,
    font_inline: HFONT,
    font_inline_reg: HFONT,
    scratch_dc: HDC,
    scratch_bmp: HBITMAP,
    scratch_old_bmp: HGDIOBJ,
    scratch_bits: *mut u32,
    scratch_w: i32,
    scratch_h: i32,
    width: i32,
    height: i32,
    dpi_scale: f32,
    bg_cache: Vec<u32>,
    bg_cache_key: (i32, i32, u8, bool),
    last_signature: String,
    fg_hook: HWINEVENTHOOK,
    pub visible: bool,
    pub drag_mode: bool,
}

impl HudWindow {
    pub fn new(cfg: &FlickConfig) -> windows::core::Result<Self> {
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
            let class_name = w!("FlickHudWindow");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(hud_wnd_proc),
                hInstance: hinst,
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let ex_style = WS_EX_TOPMOST
                | WS_EX_NOACTIVATE
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW;
            let hwnd = CreateWindowExW(
                ex_style,
                class_name,
                w!("FLICK"),
                WS_POPUP,
                cfg.pos_x,
                cfg.pos_y,
                220,
                52,
                None,
                None,
                Some(hinst),
                None,
            )?;
            let tb_msg = windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(w!(
                "TaskbarCreated"
            ));
            TASKBAR_CREATED_MSG.store(tb_msg, Ordering::Relaxed);
            HUD_HWND_GLOBAL.store(hwnd.0 as isize, Ordering::Relaxed);

            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
            let dpi_scale = dpi / 96.0;

            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(fg_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            let mut hud = Self {
                hwnd,
                screen_dc,
                mem_dc,
                hbmp: HBITMAP::default(),
                old_bmp: HGDIOBJ::default(),
                bits: ptr::null_mut(),
                font_hero: HFONT::default(),
                font_val: HFONT::default(),
                font_label: HFONT::default(),
                font_inline: HFONT::default(),
                font_inline_reg: HFONT::default(),
                scratch_dc: CreateCompatibleDC(Some(screen_dc)),
                scratch_bmp: HBITMAP::default(),
                scratch_old_bmp: HGDIOBJ::default(),
                scratch_bits: ptr::null_mut(),
                scratch_w: 0,
                scratch_h: 0,
                width: 0,
                height: 0,
                dpi_scale,
                bg_cache: Vec::new(),
                bg_cache_key: (0, 0, 0, false),
                last_signature: String::new(),
                fg_hook: hook,
                visible: !cfg.start_hidden,
                drag_mode: false,
            };
            hud.rebuild_fonts(cfg.scale_pct);
            hud.recreate_dib(360, 56)?;

            if hud.visible {
                let _ = ShowWindow(hwnd, SW_SHOWNA);
            } else {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            Ok(hud)
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        unsafe {
            let _ = ShowWindow(self.hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
            if visible {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        self.last_signature.clear();
    }

    pub fn set_drag_mode(&mut self, enabled: bool) {
        self.drag_mode = enabled;
        DRAG_ACTIVE.store(enabled, Ordering::Relaxed);
        unsafe {
            let cur = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let next = if enabled {
                cur & !WS_EX_TRANSPARENT.0
            } else {
                cur | WS_EX_TRANSPARENT.0
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next as isize);
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        self.last_signature.clear();
    }

    pub fn take_dragged_position(&self) -> Option<(i32, i32)> {
        if LAST_POS_VALID.swap(false, Ordering::AcqRel) {
            Some((
                LAST_POS_X.load(Ordering::Relaxed),
                LAST_POS_Y.load(Ordering::Relaxed),
            ))
        } else {
            None
        }
    }

    pub fn rebuild_fonts(&mut self, scale_pct: u16) {
        let factor = self.dpi_scale * (scale_pct as f32 / 100.0);
        let hero_px = -(22.0 * factor).round() as i32;
        let val_px = -(14.0 * factor).round() as i32;
        let label_px = -(10.5 * factor).round() as i32;
        let inline_px = -(13.0 * factor).round() as i32;
        unsafe {
            for f in [
                &mut self.font_hero,
                &mut self.font_val,
                &mut self.font_label,
                &mut self.font_inline,
                &mut self.font_inline_reg,
            ] {
                if !f.is_invalid() {
                    let _ = DeleteObject((*f).into());
                }
            }
            self.font_hero = CreateFontW(
                hero_px,
                0,
                0,
                0,
                700,
                0,
                0,
                0,
                FONT_CHARSET(0),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(4),
                0,
                w!("Segoe UI"),
            );
            self.font_val = CreateFontW(
                val_px,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                FONT_CHARSET(0),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(4),
                0,
                w!("Segoe UI"),
            );
            self.font_label = CreateFontW(
                label_px,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                FONT_CHARSET(0),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(4),
                0,
                w!("Segoe UI"),
            );
            self.font_inline = CreateFontW(
                inline_px,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                FONT_CHARSET(0),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(4),
                0,
                w!("Segoe UI"),
            );
            self.font_inline_reg = CreateFontW(
                inline_px,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                FONT_CHARSET(0),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(4),
                0,
                w!("Segoe UI"),
            );
        }
        self.last_signature.clear();
    }

    unsafe fn recreate_dib(&mut self, w: i32, h: i32) -> windows::core::Result<()> {
        if w == self.width && h == self.height && !self.bits.is_null() {
            return Ok(());
        }
        if !self.hbmp.is_invalid() {
            SelectObject(self.mem_dc, self.old_bmp);
            let _ = DeleteObject(self.hbmp.into());
        }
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
        let hbmp = CreateDIBSection(Some(self.mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        self.old_bmp = SelectObject(self.mem_dc, hbmp.into());
        self.hbmp = hbmp;
        self.bits = bits as *mut u32;
        self.width = w;
        self.height = h;
        Ok(())
    }

    fn ensure_bg_cache(&mut self, w: i32, h: i32, opacity_pct: u8, drag_mode: bool) {
        let key = (w, h, opacity_pct, drag_mode);
        if self.bg_cache_key == key && self.bg_cache.len() == (w * h) as usize {
            return;
        }
        self.bg_cache.clear();
        self.bg_cache.resize((w * h) as usize, 0);

        let r = 8.0f32 * self.dpi_scale;
        let bg_a = ((opacity_pct as f32 / 100.0) * 255.0).clamp(90.0, 255.0);
        let (br, bg, bb) = COL_BG_RGB;
        let (er, eg, eb, ea) = if drag_mode {
            (199.0f32, 239.0f32, 153.0f32, 220.0f32) // #C7EF99 border in drag mode
        } else {
            (255.0f32, 255.0f32, 255.0f32, 26.0f32) // quiet 1px border
        };

        let hw = w as f32 * 0.5;
        let hh = h as f32 * 0.5;
        let bx = hw - r - 0.5;
        let by = hh - r - 0.5;

        for y in 0..h {
            for x in 0..w {
                let px = (x as f32 + 0.5 - hw).abs() - bx;
                let py = (y as f32 + 0.5 - hh).abs() - by;
                let dist =
                    (px.max(0.0).powi(2) + py.max(0.0).powi(2)).sqrt() + px.max(py).min(0.0) - r;
                let fill_cov = (0.5 - dist).clamp(0.0, 1.0);
                if fill_cov <= 0.0 {
                    continue;
                }
                let border_cov =
                    (1.0 - (dist + 0.6).abs()).clamp(0.0, 1.0) * if drag_mode { 0.9 } else { 0.6 };
                let base_a = (bg_a / 255.0) * fill_cov;
                let ba_edge = (ea / 255.0) * border_cov;
                let out_a = (ba_edge + base_a * (1.0 - ba_edge)).clamp(0.0, 1.0);
                if out_a <= 0.0 {
                    continue;
                }
                let pr =
                    ((er * ba_edge) + (br * base_a * (1.0 - ba_edge))).clamp(0.0, 255.0) as u32;
                let pg =
                    ((eg * ba_edge) + (bg * base_a * (1.0 - ba_edge))).clamp(0.0, 255.0) as u32;
                let pb =
                    ((eb * ba_edge) + (bb * base_a * (1.0 - ba_edge))).clamp(0.0, 255.0) as u32;
                let pa = (out_a * 255.0) as u32;
                self.bg_cache[(y * w + x) as usize] = (pa << 24) | (pr << 16) | (pg << 8) | pb;
            }
        }
        self.bg_cache_key = key;
    }

    pub fn invalidate(&mut self) {
        self.last_signature.clear();
    }

    unsafe fn draw_str(&self, font: HFONT, color_rgb: u32, x: i32, y: i32, s: &str) {
        SelectObject(self.mem_dc, font.into());
        SetTextColor(self.mem_dc, rgb_to_bgr(color_rgb));
        let wide: Vec<u16> = s.encode_utf16().collect();
        let _ = TextOutW(self.mem_dc, x, y, &wide);
    }

    unsafe fn measure_str(&self, font: HFONT, s: &str) -> i32 {
        SelectObject(self.mem_dc, font.into());
        let wide: Vec<u16> = s.encode_utf16().collect();
        let mut sz = SIZE::default();
        let _ = GetTextExtentPoint32W(self.mem_dc, &wide, &mut sz);
        sz.cx
    }

    unsafe fn ensure_scratch_dib(&mut self, w: i32, h: i32) -> windows::core::Result<()> {
        if w <= self.scratch_w && h <= self.scratch_h && !self.scratch_bits.is_null() {
            return Ok(());
        }
        let nw = w.max(self.scratch_w).max(64);
        let nh = h.max(self.scratch_h).max(24);
        if !self.scratch_bmp.is_invalid() {
            SelectObject(self.scratch_dc, self.scratch_old_bmp);
            let _ = DeleteObject(self.scratch_bmp.into());
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: nw,
                biHeight: -nh,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = ptr::null_mut();
        let hbmp = CreateDIBSection(
            Some(self.scratch_dc),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )?;
        self.scratch_old_bmp = SelectObject(self.scratch_dc, hbmp.into());
        self.scratch_bmp = hbmp;
        self.scratch_bits = bits as *mut u32;
        self.scratch_w = nw;
        self.scratch_h = nh;
        Ok(())
    }

    /// True grayscale anti-aliased text compositing onto a premultiplied ARGB DIB.
    /// Eliminates GDI's zero-alpha corruption and jagged binary-alpha edges completely.
    unsafe fn draw_aa_text(
        &mut self,
        font: HFONT,
        color_rgb: u32,
        dst_x: i32,
        dst_y: i32,
        s: &str,
    ) {
        if s.is_empty() || self.bits.is_null() {
            return;
        }
        let sw = self.width;
        let sh = self.height;
        if self.ensure_scratch_dib(sw, sh).is_err() {
            return;
        }
        let sc_w = self.scratch_w;
        let sc_slice =
            std::slice::from_raw_parts_mut(self.scratch_bits, (sc_w * self.scratch_h) as usize);
        let tw = self.measure_str(font, s).min(sw - dst_x.max(0)).max(0);
        let draw_w = (tw + 4).min(sc_w);
        let draw_h = sh.min(self.scratch_h);
        if draw_w <= 0 || draw_h <= 0 {
            return;
        }
        for row in 0..draw_h {
            let start = (row * sc_w) as usize;
            sc_slice[start..start + draw_w as usize].fill(0);
        }

        SetBkMode(self.scratch_dc, TRANSPARENT);
        let old = SelectObject(self.scratch_dc, font.into());
        SetTextColor(self.scratch_dc, COLORREF(0x00FF_FFFF)); // pure white luminance mask
        let wide: Vec<u16> = s.encode_utf16().collect();
        let _ = TextOutW(self.scratch_dc, 0, 0, &wide);
        SelectObject(self.scratch_dc, old);

        let sr = ((color_rgb >> 16) & 0xFF) as f32 / 255.0;
        let sg = ((color_rgb >> 8) & 0xFF) as f32 / 255.0;
        let sb = (color_rgb & 0xFF) as f32 / 255.0;
        let dst_slice = std::slice::from_raw_parts_mut(self.bits, (sw * sh) as usize);

        for row in 0..draw_h {
            let py = dst_y + row;
            if py < 0 || py >= sh {
                continue;
            }
            let srow = (row * sc_w) as usize;
            let drow = (py * sw) as usize;
            for col in 0..draw_w {
                let px = dst_x + col;
                if px < 0 || px >= sw {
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

                // Premultiplied src-over composite.
                let oa = (sa + da * inv).clamp(0.0, 1.0);
                let or = ((sr * sa + dr * inv) * 255.0).round().min(255.0) as u32;
                let og = ((sg * sa + dg * inv) * 255.0).round().min(255.0) as u32;
                let ob = ((sb * sa + db * inv) * 255.0).round().min(255.0) as u32;
                let oa_u = (oa * 255.0).round().min(255.0) as u32;
                dst_slice[drow + px as usize] = (oa_u << 24) | (or << 16) | (og << 8) | ob;
            }
        }
    }

    fn build_inline_runs(cfg: &FlickConfig, snap: &HudSnapshot) -> Vec<InlineRun> {
        let mut runs: Vec<InlineRun> = Vec::new();
        let has = |m: MetricId| cfg.visible_metrics.contains(&m);
        let use_lime = cfg.inline_lime_accent
            || matches!(cfg.inline_preset, crate::metrics::InlinePreset::Signature);
        let white = 0xEDF1F5u32;
        let label_col = 0x9CA7B4u32;

        let push_sep = |runs: &mut Vec<InlineRun>| {
            if !runs.is_empty() {
                match cfg.inline_separator {
                    crate::metrics::InlineSeparator::Pipe => runs.push(InlineRun::Hairline),
                    crate::metrics::InlineSeparator::Dot => {
                        runs.push(InlineRun::Text("  ·  ".into(), label_col, false))
                    }
                    crate::metrics::InlineSeparator::Space => {
                        runs.push(InlineRun::Text("    ".into(), label_col, false))
                    }
                }
            }
        };

        // FPS / 1% Low / Frametime group — gated strictly by visible_metrics
        let mut fps_group_any = false;
        if has(MetricId::Fps) {
            if let Some(fps) = snap.fps_avg {
                let fps_col = if use_lime { COL_LIME_RGB } else { white };
                if use_lime {
                    runs.push(InlineRun::Text(format!("{:.0} FPS", fps), fps_col, true));
                } else {
                    runs.push(InlineRun::Text("FPS ".into(), label_col, false));
                    runs.push(InlineRun::Text(format!("{:.0}", fps), fps_col, true));
                }
                fps_group_any = true;
            }
        }
        if has(MetricId::Fps1pLow) {
            if let Some(low) = snap.fps_1p_low {
                let prefix = if fps_group_any {
                    "  1% Low "
                } else {
                    "1% Low "
                };
                runs.push(InlineRun::Text(prefix.into(), label_col, false));
                runs.push(InlineRun::Text(format!("{:.0}", low), white, true));
                fps_group_any = true;
            }
        }
        if has(MetricId::Frametime) {
            if let Some(ft) = snap.frametime_ms {
                let prefix = if fps_group_any { "  " } else { "" };
                runs.push(InlineRun::Text(
                    format!("{prefix}{:.1} ms", ft),
                    white,
                    false,
                ));
            }
        }

        // GPU group — gated strictly by visible_metrics
        let gpu_pct = if has(MetricId::Gpu) {
            snap.gpu_pct
        } else {
            None
        };
        let gpu_temp = if has(MetricId::GpuTemp) {
            snap.gpu_temp_c
        } else {
            None
        };
        let gpu_clock = if has(MetricId::GpuClock) {
            snap.gpu_clock_mhz
        } else {
            None
        };
        let gpu_power = if has(MetricId::GpuPower) {
            snap.gpu_power_w
        } else {
            None
        };
        if gpu_pct.is_some() || gpu_temp.is_some() || gpu_clock.is_some() || gpu_power.is_some() {
            push_sep(&mut runs);
            runs.push(InlineRun::Text("GPU ".into(), label_col, false));
            let mut first = true;
            if let Some(u) = gpu_pct {
                runs.push(InlineRun::Text(format!("{:.0}%", u), white, true));
                first = false;
            }
            if let Some(t) = gpu_temp {
                if !first {
                    runs.push(InlineRun::Text("  ".into(), label_col, false));
                }
                runs.push(InlineRun::Text(format!("{}°C", t), white, true));
                first = false;
            }
            if let Some(c) = gpu_clock {
                if !first {
                    runs.push(InlineRun::Text("  ".into(), label_col, false));
                }
                runs.push(InlineRun::Text(format!("{} MHz", c), label_col, false));
                first = false;
            }
            if let Some(p) = gpu_power {
                if !first {
                    runs.push(InlineRun::Text("  ".into(), label_col, false));
                }
                runs.push(InlineRun::Text(format!("{:.0} W", p), label_col, false));
            }
        }

        if has(MetricId::Cpu) {
            if let Some(cpu) = snap.cpu_pct {
                push_sep(&mut runs);
                runs.push(InlineRun::Text("CPU ".into(), label_col, false));
                runs.push(InlineRun::Text(format!("{:.0}%", cpu), white, true));
            }
        }

        if has(MetricId::Ram) {
            if let Some(ram) = snap.ram_used_gb {
                push_sep(&mut runs);
                runs.push(InlineRun::Text("RAM ".into(), label_col, false));
                runs.push(InlineRun::Text(format!("{:.1} GB", ram), white, true));
            }
        }

        if has(MetricId::Vram) {
            if let Some(vram) = snap.vram_used_gb {
                push_sep(&mut runs);
                runs.push(InlineRun::Text("VRAM ".into(), label_col, false));
                runs.push(InlineRun::Text(format!("{:.1} GB", vram), white, true));
            }
        }

        if runs.is_empty() {
            runs.push(InlineRun::Text("FLICK  --".into(), label_col, false));
        }
        runs
    }

    fn render_inline(&mut self, cfg: &FlickConfig, snap: &HudSnapshot) -> bool {
        let runs = Self::build_inline_runs(cfg, snap);
        let mut sig = format!(
            "INL:{:?}:{:?}:{}:{}:{}:{}",
            cfg.inline_preset,
            cfg.inline_separator,
            cfg.inline_lime_accent,
            cfg.inline_outline,
            cfg.inline_bg_opacity_pct,
            cfg.scale_pct
        );
        for r in &runs {
            match r {
                InlineRun::Hairline => sig.push_str("|#"),
                InlineRun::Text(txt, col, semibold) => {
                    sig.push('|');
                    sig.push_str(txt);
                    sig.push(':');
                    sig.push_str(&col.to_string());
                    sig.push(if *semibold { 'B' } else { 'R' });
                }
            }
        }
        if sig == self.last_signature {
            return false;
        }
        self.last_signature = sig;

        let f = self.dpi_scale * (cfg.scale_pct as f32 / 100.0);
        let px = |v: f32| -> i32 { (v * f).round() as i32 };
        let pad_x = px(12.0);
        let h = px(26.0);
        let sep_gap = px(10.0);

        unsafe {
            let mut content_w = 0i32;
            for r in &runs {
                match r {
                    InlineRun::Hairline => content_w += sep_gap * 2 + 1,
                    InlineRun::Text(txt, _, semibold) => {
                        let fnt = if *semibold {
                            self.font_inline
                        } else {
                            self.font_inline_reg
                        };
                        content_w += self.measure_str(fnt, txt);
                    }
                }
            }
            let w = (pad_x * 2 + content_w).max(px(72.0));
            if self.recreate_dib(w, h).is_err() {
                return false;
            }

            {
                let pixels = std::slice::from_raw_parts_mut(self.bits, (w * h) as usize);
                if cfg.inline_bg_opacity_pct > 0 || self.drag_mode {
                    let eff_op = if self.drag_mode && cfg.inline_bg_opacity_pct < 55 {
                        55
                    } else {
                        cfg.inline_bg_opacity_pct
                    };
                    self.ensure_bg_cache(w, h, eff_op, self.drag_mode);
                    pixels.copy_from_slice(&self.bg_cache);
                } else {
                    pixels.fill(0);
                }
            }

            let base_y = px(4.0);
            let mut cur_x = pad_x;

            for r in &runs {
                match r {
                    InlineRun::Hairline => {
                        let pixels = std::slice::from_raw_parts_mut(self.bits, (w * h) as usize);
                        fill_rect_argb(
                            pixels,
                            w,
                            h,
                            cur_x + sep_gap,
                            px(7.0),
                            1,
                            px(12.0),
                            0x48FF_FFFF,
                        );
                        cur_x += sep_gap * 2 + 1;
                    }
                    InlineRun::Text(txt, col, semibold) => {
                        let fnt = if *semibold {
                            self.font_inline
                        } else {
                            self.font_inline_reg
                        };
                        // Optional soft 1px drop shadow (NOT a 5-way heavy sticker outline).
                        if cfg.inline_outline {
                            self.draw_aa_text(fnt, 0x050709, cur_x + 1, base_y + 1, txt);
                        }
                        self.draw_aa_text(fnt, *col, cur_x, base_y, txt);
                        cur_x += self.measure_str(fnt, txt);
                    }
                }
            }

            let mut wr = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut wr);
            let dst_pt = if !self.drag_mode {
                let mon = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(mon, &mut mi).as_bool() {
                    let mx = (cfg.margin_x_dip as f32 * self.dpi_scale).round() as i32;
                    let my = (cfg.margin_y_dip as f32 * self.dpi_scale).round() as i32;
                    let (ax, ay) = cfg.anchor.place(
                        mi.rcWork.left,
                        mi.rcWork.top,
                        mi.rcWork.right,
                        mi.rcWork.bottom,
                        w,
                        h,
                        mx,
                        my,
                    );
                    POINT { x: ax, y: ay }
                } else {
                    POINT {
                        x: wr.left,
                        y: wr.top,
                    }
                }
            } else {
                POINT {
                    x: wr.left,
                    y: wr.top,
                }
            };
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
        }
        true
    }

    pub fn render(&mut self, cfg: &FlickConfig, snap: &HudSnapshot) -> bool {
        if !self.visible {
            return false;
        }
        if cfg.layout == LayoutPreset::Inline {
            return self.render_inline(cfg, snap);
        }
        let metrics = cfg.effective_metrics();
        let mut sig = String::with_capacity(128);
        sig.push_str(cfg.layout.as_str());
        sig.push(':');
        sig.push_str(&cfg.opacity_pct.to_string());
        sig.push(':');
        sig.push_str(&cfg.scale_pct.to_string());
        sig.push(':');
        sig.push(if self.drag_mode { 'D' } else { 'L' });

        let formatted: Vec<(MetricId, String, u32)> = metrics
            .iter()
            .map(|&id| {
                let s = snap.format_metric(id);
                let col = snap.metric_alert_color(id);
                sig.push('|');
                sig.push_str(id.label());
                sig.push('=');
                sig.push_str(&s);
                (id, s, col)
            })
            .collect();

        if sig == self.last_signature {
            return false;
        }
        self.last_signature = sig;

        let f = self.dpi_scale * (cfg.scale_pct as f32 / 100.0);
        let px = |v: f32| -> i32 { (v * f).round() as i32 };

        let (w, h, compact_widths) = unsafe {
            match cfg.layout {
                LayoutPreset::Minimal => (px(156.0), px(52.0), Vec::new()),
                LayoutPreset::Vertical => (px(252.0), px(198.0), Vec::new()),
                _ => {
                    let gap = px(18.0);
                    let mut widths = Vec::with_capacity(formatted.len());
                    let mut sec_total = 0i32;
                    for (id, val, _) in &formatted {
                        if *id == MetricId::Fps {
                            continue;
                        }
                        let vw = self.measure_str(self.font_val, val);
                        let lw = self.measure_str(self.font_label, id.label());
                        let cw = vw.max(lw).max(px(36.0));
                        widths.push(cw);
                        sec_total += cw + gap;
                    }
                    let hero_w = self
                        .measure_str(self.font_hero, &snap.format_metric(MetricId::Fps))
                        .max(px(48.0));
                    let total_w = px(14.0) * 2 + hero_w + px(28.0) + sec_total.saturating_sub(gap);
                    (total_w, px(56.0), widths)
                }
            }
        };

        unsafe {
            if self.recreate_dib(w, h).is_err() {
                return false;
            }
            self.ensure_bg_cache(w, h, cfg.opacity_pct, self.drag_mode);
            let pixels = std::slice::from_raw_parts_mut(self.bits, (w * h) as usize);
            pixels.copy_from_slice(&self.bg_cache);

            SetBkMode(self.mem_dc, TRANSPARENT);
            let old_font = SelectObject(self.mem_dc, self.font_label.into());

            match cfg.layout {
                LayoutPreset::Minimal => {
                    let fps_val = snap.format_metric(MetricId::Fps);
                    let fps_col = if snap.fps_avg.is_some() {
                        COL_LIME_RGB
                    } else {
                        COL_UNAVAIL_RGB
                    };
                    self.draw_str(self.font_hero, fps_col, px(14.0), px(8.0), &fps_val);
                    self.draw_str(self.font_label, COL_MUTED_RGB, px(15.0), px(31.0), "FPS");

                    fill_rect_argb(pixels, w, h, px(68.0), px(12.0), 1, px(28.0), COL_DIVIDER);

                    let ft_val = snap.format_metric(MetricId::Frametime);
                    let ft_col = snap.metric_alert_color(MetricId::Frametime);
                    self.draw_str(self.font_val, ft_col, px(82.0), px(14.0), &ft_val);
                    self.draw_str(
                        self.font_label,
                        COL_MUTED_RGB,
                        px(82.0),
                        px(31.0),
                        "Frametime",
                    );
                }
                LayoutPreset::Vertical => {
                    // Header: lime dot + FLICK | DISPLAYED FPS
                    fill_rect_argb(
                        pixels,
                        w,
                        h,
                        px(14.0),
                        px(14.0),
                        px(8.0),
                        px(8.0),
                        COL_LIME_ARGB,
                    );
                    self.draw_str(self.font_label, COL_TEXT_RGB, px(27.0), px(11.0), "FLICK");
                    self.draw_str(
                        self.font_label,
                        COL_MUTED_RGB,
                        px(158.0),
                        px(11.0),
                        "DISPLAYED FPS",
                    );

                    // Hero row: FPS | 1% Low | Frame ms
                    let fps_val = snap.format_metric(MetricId::Fps);
                    let fps_col = if snap.fps_avg.is_some() {
                        COL_LIME_RGB
                    } else {
                        COL_UNAVAIL_RGB
                    };
                    self.draw_str(self.font_hero, fps_col, px(14.0), px(32.0), &fps_val);
                    self.draw_str(
                        self.font_label,
                        COL_MUTED_RGB,
                        px(14.0),
                        px(57.0),
                        "Average FPS",
                    );

                    let low1 = snap.format_metric(MetricId::Fps1pLow);
                    self.draw_str(
                        self.font_val,
                        snap.metric_alert_color(MetricId::Fps1pLow),
                        px(96.0),
                        px(38.0),
                        &low1,
                    );
                    self.draw_str(self.font_label, COL_MUTED_RGB, px(96.0), px(57.0), "1% Low");

                    let ft = snap.format_metric(MetricId::Frametime);
                    self.draw_str(
                        self.font_val,
                        snap.metric_alert_color(MetricId::Frametime),
                        px(158.0),
                        px(38.0),
                        &ft,
                    );
                    self.draw_str(self.font_label, COL_MUTED_RGB, px(158.0), px(57.0), "Frame");

                    fill_rect_argb(
                        pixels,
                        w,
                        h,
                        px(14.0),
                        px(78.0),
                        w - px(28.0),
                        1,
                        COL_DIVIDER,
                    );

                    // Sleek 2px metric progress bars
                    let bar_w = w - px(28.0);
                    let gpu_pct = snap.gpu_pct.unwrap_or(0.0).clamp(0.0, 100.0);
                    let cpu_pct = snap.cpu_pct.unwrap_or(0.0).clamp(0.0, 100.0);
                    let vram_pct = match (snap.vram_used_gb, snap.vram_total_gb) {
                        (Some(u), Some(t)) if t > 0.0 => (u / t * 100.0).clamp(0.0, 100.0),
                        (Some(u), None) => (u / 8.0 * 100.0).clamp(0.0, 100.0),
                        _ => 0.0,
                    };
                    let ram_pct = match (snap.ram_used_gb, snap.ram_total_gb) {
                        (Some(u), Some(t)) if t > 0.0 => (u / t * 100.0).clamp(0.0, 100.0),
                        _ => 0.0,
                    };

                    let rows = [
                        (
                            "GPU",
                            format!("{}", snap.format_metric(MetricId::Gpu)),
                            gpu_pct,
                            snap.gpu_pct.is_some(),
                        ),
                        (
                            "CPU",
                            format!("{}", snap.format_metric(MetricId::Cpu)),
                            cpu_pct,
                            snap.cpu_pct.is_some(),
                        ),
                        (
                            "VRAM",
                            format!("{}", snap.format_metric(MetricId::Vram)),
                            vram_pct,
                            snap.vram_used_gb.is_some(),
                        ),
                        (
                            "RAM",
                            format!("{}", snap.format_metric(MetricId::Ram)),
                            ram_pct,
                            snap.ram_used_gb.is_some(),
                        ),
                    ];
                    for (i, (lbl, val, pct, avail)) in rows.iter().enumerate() {
                        let y = px(88.0 + i as f32 * 26.0);
                        self.draw_str(self.font_label, COL_MUTED_RGB, px(14.0), y, lbl);
                        self.draw_str(
                            self.font_label,
                            if *avail {
                                COL_TEXT_RGB
                            } else {
                                COL_UNAVAIL_RGB
                            },
                            px(192.0),
                            y,
                            val,
                        );
                        fill_rect_argb(
                            pixels,
                            w,
                            h,
                            px(14.0),
                            y + px(16.0),
                            bar_w,
                            px(3.0),
                            COL_TRACK,
                        );
                        if *avail {
                            let fw = ((bar_w as f32) * (*pct / 100.0)).round() as i32;
                            fill_rect_argb(
                                pixels,
                                w,
                                h,
                                px(14.0),
                                y + px(16.0),
                                fw,
                                px(3.0),
                                COL_LIME_ARGB,
                            );
                        }
                    }
                }
                _ => {
                    // Compact: dominant FPS on left + thin divider + independently measured cells
                    let fps_val = snap.format_metric(MetricId::Fps);
                    let fps_col = if snap.fps_avg.is_some() {
                        COL_LIME_RGB
                    } else {
                        COL_UNAVAIL_RGB
                    };
                    let hero_w = self.measure_str(self.font_hero, &fps_val).max(px(48.0));
                    self.draw_str(self.font_hero, fps_col, px(14.0), px(9.0), &fps_val);
                    self.draw_str(self.font_label, COL_MUTED_RGB, px(15.0), px(34.0), "FPS");

                    let div_x = px(14.0) + hero_w + px(13.0);
                    fill_rect_argb(pixels, w, h, div_x, px(12.0), 1, px(30.0), COL_DIVIDER);

                    let mut cur_x = div_x + px(15.0);
                    let mut wi = 0usize;
                    for (id, val, color) in &formatted {
                        if *id == MetricId::Fps {
                            continue;
                        }
                        self.draw_str(self.font_val, *color, cur_x, px(15.0), val);
                        self.draw_str(self.font_label, COL_MUTED_RGB, cur_x, px(34.0), id.label());
                        cur_x += compact_widths.get(wi).copied().unwrap_or(px(48.0)) + px(18.0);
                        wi += 1;
                    }
                }
            }
            SelectObject(self.mem_dc, old_font);

            for (dst, &bg) in pixels.iter_mut().zip(self.bg_cache.iter()) {
                if (*dst & 0x00FF_FFFF) != (bg & 0x00FF_FFFF) && (*dst >> 24) == 0 {
                    *dst |= 0xFF00_0000;
                }
            }

            let mut wr = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut wr);
            // Monitor-aware 9-point anchor placement (supports negative coordinates & per-layout DIP margins).
            let dst_pt = if !self.drag_mode {
                let mon = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(mon, &mut mi).as_bool() {
                    let mx = (cfg.margin_x_dip as f32 * self.dpi_scale).round() as i32;
                    let my = (cfg.margin_y_dip as f32 * self.dpi_scale).round() as i32;
                    let (ax, ay) = cfg.anchor.place(
                        mi.rcWork.left,
                        mi.rcWork.top,
                        mi.rcWork.right,
                        mi.rcWork.bottom,
                        w,
                        h,
                        mx,
                        my,
                    );
                    POINT { x: ax, y: ay }
                } else {
                    POINT {
                        x: wr.left,
                        y: wr.top,
                    }
                }
            } else {
                POINT {
                    x: wr.left,
                    y: wr.top,
                }
            };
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
        }
        true
    }
}

impl Drop for HudWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.fg_hook.is_invalid() {
                let _ = UnhookWinEvent(self.fg_hook);
            }
            for f in [
                self.font_hero,
                self.font_val,
                self.font_label,
                self.font_inline,
                self.font_inline_reg,
            ] {
                if !f.is_invalid() {
                    let _ = DeleteObject(f.into());
                }
            }
            if !self.scratch_bmp.is_invalid() {
                SelectObject(self.scratch_dc, self.scratch_old_bmp);
                let _ = DeleteObject(self.scratch_bmp.into());
            }
            let _ = DeleteDC(self.scratch_dc);
            if !self.hbmp.is_invalid() {
                SelectObject(self.mem_dc, self.old_bmp);
                let _ = DeleteObject(self.hbmp.into());
            }
            let _ = DeleteDC(self.mem_dc);
            let _ = ReleaseDC(None, self.screen_dc);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::InlinePreset;

    fn runs_text(runs: &[InlineRun]) -> String {
        runs.iter()
            .map(|r| match r {
                InlineRun::Hairline => "|".to_string(),
                InlineRun::Text(s, _, _) => s.clone(),
            })
            .collect()
    }

    #[test]
    fn inline_runs_respect_visible_metrics_toggles() {
        let mut cfg = FlickConfig::default();
        cfg.layout = LayoutPreset::Inline;
        cfg.apply_inline_preset(InlinePreset::Full);

        let snap = HudSnapshot {
            fps_avg: Some(144.0),
            fps_1p_low: Some(112.0),
            frametime_ms: Some(6.9),
            gpu_pct: Some(96.0),
            gpu_temp_c: Some(68),
            gpu_clock_mhz: Some(2370),
            gpu_power_w: Some(72.0),
            cpu_pct: Some(23.0),
            ram_used_gb: Some(9.7),
            vram_used_gb: Some(4.8),
            ..Default::default()
        };

        let full = runs_text(&HudWindow::build_inline_runs(&cfg, &snap));
        assert!(full.contains("VRAM"), "expected VRAM when enabled: {full}");
        assert!(
            full.contains("1% Low"),
            "expected 1% Low when enabled: {full}"
        );
        assert!(full.contains("MHz"), "expected MHz when enabled: {full}");

        cfg.visible_metrics
            .retain(|&m| m != MetricId::Vram && m != MetricId::Fps1pLow && m != MetricId::GpuClock);
        let filtered = runs_text(&HudWindow::build_inline_runs(&cfg, &snap));
        assert!(
            !filtered.contains("VRAM"),
            "VRAM should be hidden when disabled: {filtered}"
        );
        assert!(
            !filtered.contains("1% Low"),
            "1% Low should be hidden when disabled: {filtered}"
        );
        assert!(
            !filtered.contains("MHz"),
            "MHz should be hidden when disabled: {filtered}"
        );
        assert!(
            filtered.contains("GPU "),
            "GPU label should remain: {filtered}"
        );
    }
}
