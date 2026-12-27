use crate::autostart;
use crate::config::FlickConfig;
use crate::diagnostics::{build_diagnostic_report, RuntimeDiagnostics};
use crate::metrics::{
    Anchor, InlinePreset, InlineSeparator, LayoutPreset, MetricId, ResourceProfile,
};
use crate::security::EXPECTED_PRESENTMON_SHA256;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWINDOWATTRIBUTE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, FillRect, GetMonitorInfoW, InvalidateRect,
    LineTo, MonitorFromWindow, MoveToEx, Polygon, RoundRect, ScreenToClient, SelectObject,
    SetBkMode, SetTextColor, TextOutW, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION,
    FONT_QUALITY, HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, PS_SOLID,
    SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowRect, IsWindow, IsZoomed, LoadImageW, RegisterClassW, SendMessageW, SetWindowLongPtrW,
    ShowWindow, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HICON, HTBOTTOM, HTBOTTOMLEFT,
    HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTCLOSE, HTLEFT, HTMAXBUTTON, HTMINBUTTON, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, MINMAXINFO,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND,
    WM_GETMINMAXINFO, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDOWN,
    WM_NCMOUSEMOVE, WM_NCPAINT, WM_PAINT, WM_SETICON, WM_SIZE, WNDCLASSW, WS_MAXIMIZEBOX,
    WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

// FLICK 1.0 Brand Palette
const COL_BG: u32 = 0x121417;
const COL_TITLEBAR: u32 = 0x0B0D10;
const COL_SIDEBAR: u32 = 0x0E1013;
const COL_CARD: u32 = 0x1A1E24;
const COL_CARD_ACTIVE: u32 = 0x22291F;
const COL_BORDER: u32 = 0x262C36;
const COL_LIME: u32 = 0xC7EF99;
const COL_TEXT: u32 = 0xEDF1F5;
const COL_MUTED: u32 = 0x929EAA;
const COL_BADGE_BG: u32 = 0x1D2E20;
const COL_BTN_HOVER: u32 = 0x242A33;
const COL_CLOSE_HOVER: u32 = 0xC42B1C;
const COL_SWITCH_OFF: u32 = 0x2A313C;

const TITLEBAR_H_96: f32 = 38.0;
const WIN_BTN_W_96: f32 = 44.0;
const RESIZE_BORDER: i32 = 6;
pub const APP_VERSION: &str = "1.0.0-rc.1";

fn bgr(rgb: u32) -> COLORREF {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    COLORREF((b << 16) | (g << 8) | r)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General = 0,
    Appearance = 1,
    Metrics = 2,
    Position = 3,
    Performance = 4,
    About = 5,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HoverBtn {
    None,
    Min,
    Max,
    Close,
}

#[derive(Clone, Copy)]
struct HitZone {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    action: HitAction,
}

#[derive(Clone, Copy)]
enum HitAction {
    Nav(Page),
    ToggleAutostart,
    ToggleStartMin,
    ToggleAutoShowGames,
    ToggleGameToast,
    ToggleBatteryGuard,
    Layout(LayoutPreset),
    InlinePreset(InlinePreset),
    ToggleLime,
    ToggleShadow,
    SepCycle,
    OpacityDelta(i8),
    ScaleDelta(i16),
    ToggleMetric(usize),
    Profile(ResourceProfile),
    SetHz(u8),
    SetAnchor(Anchor),
    MarginXDelta(i32),
    MarginYDelta(i32),
    ResetPosition,
    ExportDiagnostics,
    RestoreDefaults,
}

pub enum PanelAction {
    ConfigChanged(FlickConfig),
    Closed,
}

struct PanelState {
    cfg: FlickConfig,
    page: Page,
    hover_btn: HoverBtn,
    autostart_on: bool,
    status_msg: String,
    diag: RuntimeDiagnostics,
    actions: Vec<PanelAction>,
    hits: Vec<HitZone>,
    dpi: f32,
    font_title: HFONT,
    font_h2: HFONT,
    font_body: HFONT,
    font_bold: HFONT,
    font_small: HFONT,
    font_hero: HFONT,
    hicon_big: HICON,
    hicon_small: HICON,
}

impl PanelState {
    fn px(&self, v: f32) -> i32 {
        (v * self.dpi).round() as i32
    }

    fn titlebar_h(&self) -> i32 {
        self.px(TITLEBAR_H_96)
    }

    fn win_btn_w(&self) -> i32 {
        self.px(WIN_BTN_W_96)
    }

    unsafe fn draw_text(&self, hdc: HDC, font: HFONT, rgb: u32, x: i32, y: i32, s: &str) {
        SelectObject(hdc, font.into());
        SetTextColor(hdc, bgr(rgb));
        let wide: Vec<u16> = s.encode_utf16().collect();
        let _ = TextOutW(hdc, x, y, &wide);
    }

    unsafe fn fill_rect(&self, hdc: HDC, x: i32, y: i32, w: i32, h: i32, fill: u32) {
        let rc = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let br = CreateSolidBrush(bgr(fill));
        FillRect(hdc, &rc, br);
        let _ = DeleteObject(br.into());
    }

    unsafe fn fill_round(
        &self,
        hdc: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        fill: u32,
        border: u32,
    ) {
        let br = CreateSolidBrush(bgr(fill));
        let pen = CreatePen(PS_SOLID, 1, bgr(border));
        let ob = SelectObject(hdc, br.into());
        let op = SelectObject(hdc, pen.into());
        let _ = RoundRect(hdc, x, y, x + w, y + h, r, r);
        SelectObject(hdc, op);
        SelectObject(hdc, ob);
        let _ = DeleteObject(pen.into());
        let _ = DeleteObject(br.into());
    }

    unsafe fn draw_line(&self, hdc: HDC, x0: i32, y0: i32, x1: i32, y1: i32, rgb: u32) {
        let pen = CreatePen(PS_SOLID, 1, bgr(rgb));
        let op = SelectObject(hdc, pen.into());
        let _ = MoveToEx(hdc, x0, y0, None);
        let _ = LineTo(hdc, x1, y1);
        SelectObject(hdc, op);
        let _ = DeleteObject(pen.into());
    }

    /// Official slanted geometric FLICK speed-F symbol matching brandkit/flick.ico.
    unsafe fn draw_brand_mark(&self, hdc: HDC, x: i32, y: i32, sz: i32) {
        self.fill_round(hdc, x, y, sz, sz, self.px(5.0), COL_LIME, COL_LIME);
        let pt = |nx: f32, ny: f32| POINT {
            x: x + ((nx / 100.0) * sz as f32).round() as i32,
            y: y + ((ny / 100.0) * sz as f32).round() as i32,
        };
        let poly = [
            pt(31.0, 18.0),
            pt(77.0, 18.0),
            pt(72.0, 35.0),
            pt(46.0, 35.0),
            pt(42.5, 47.0),
            pt(66.0, 47.0),
            pt(61.5, 62.0),
            pt(38.0, 62.0),
            pt(32.5, 82.0),
            pt(16.0, 82.0),
        ];
        let br = CreateSolidBrush(bgr(COL_TITLEBAR));
        let pen = CreatePen(PS_SOLID, 1, bgr(COL_TITLEBAR));
        let ob = SelectObject(hdc, br.into());
        let op = SelectObject(hdc, pen.into());
        let _ = Polygon(hdc, &poly);
        SelectObject(hdc, op);
        SelectObject(hdc, ob);
        let _ = DeleteObject(pen.into());
        let _ = DeleteObject(br.into());
    }

    unsafe fn draw_switch_row(
        &mut self,
        hdc: HDC,
        x: i32,
        y: i32,
        w: i32,
        title: &str,
        desc: &str,
        on: bool,
        action: HitAction,
    ) {
        let row_h = self.px(52.0);
        self.draw_text(hdc, self.font_bold, COL_TEXT, x, y + self.px(6.0), title);
        self.draw_text(hdc, self.font_small, COL_MUTED, x, y + self.px(26.0), desc);

        let sw_w = self.px(40.0);
        let sw_h = self.px(22.0);
        let sw_x = x + w - sw_w;
        let sw_y = y + (row_h - sw_h) / 2;
        let track = if on { COL_LIME } else { COL_SWITCH_OFF };
        let knob = if on { COL_TITLEBAR } else { COL_TEXT };
        self.fill_round(hdc, sw_x, sw_y, sw_w, sw_h, sw_h, track, track);
        let kn = self.px(16.0);
        let kx = if on {
            sw_x + sw_w - kn - self.px(3.0)
        } else {
            sw_x + self.px(3.0)
        };
        let ky = sw_y + self.px(3.0);
        self.fill_round(hdc, kx, ky, kn, kn, kn, knob, knob);

        self.draw_line(hdc, x, y + row_h, x + w, y + row_h, COL_BORDER);
        self.hits.push(HitZone {
            x,
            y,
            w,
            h: row_h,
            action,
        });
    }

    unsafe fn draw_pill_btn(
        &mut self,
        hdc: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: &str,
        active: bool,
        action: HitAction,
    ) {
        let bg = if active { COL_CARD_ACTIVE } else { COL_CARD };
        let bd = if active { COL_LIME } else { COL_BORDER };
        let fg = if active { COL_LIME } else { COL_TEXT };
        self.fill_round(hdc, x, y, w, h, self.px(8.0), bg, bd);
        self.draw_text(
            hdc,
            if active {
                self.font_bold
            } else {
                self.font_body
            },
            fg,
            x + self.px(12.0),
            y + (h - self.px(16.0)) / 2,
            label,
        );
        self.hits.push(HitZone { x, y, w, h, action });
    }

    unsafe fn paint(&mut self, hwnd: HWND, hdc: HDC) {
        self.hits.clear();
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        let tb_h = self.titlebar_h();
        let bw = self.win_btn_w();
        SetBkMode(hdc, TRANSPARENT);

        self.fill_rect(hdc, 0, 0, cw, ch, COL_BG);
        self.fill_rect(hdc, 0, 0, cw, tb_h, COL_TITLEBAR);
        self.fill_rect(hdc, 0, tb_h - 1, cw, 1, COL_BORDER);

        // Titlebar brand mark & title
        self.draw_brand_mark(
            hdc,
            self.px(14.0),
            (tb_h - self.px(20.0)) / 2,
            self.px(20.0),
        );
        self.draw_text(
            hdc,
            self.font_bold,
            COL_TEXT,
            self.px(42.0),
            (tb_h - self.px(16.0)) / 2,
            "FLICK",
        );
        self.draw_text(
            hdc,
            self.font_small,
            COL_MUTED,
            self.px(84.0),
            (tb_h - self.px(14.0)) / 2,
            "Control Center",
        );

        // Window buttons
        let close_x = cw - bw;
        let max_x = cw - bw * 2;
        let min_x = cw - bw * 3;
        let cy_mid = tb_h / 2;

        if self.hover_btn == HoverBtn::Min {
            self.fill_rect(hdc, min_x, 0, bw, tb_h - 1, COL_BTN_HOVER);
        }
        if self.hover_btn == HoverBtn::Max {
            self.fill_rect(hdc, max_x, 0, bw, tb_h - 1, COL_BTN_HOVER);
        }
        if self.hover_btn == HoverBtn::Close {
            self.fill_rect(hdc, close_x, 0, bw, tb_h - 1, COL_CLOSE_HOVER);
        }

        let m_cx = min_x + bw / 2;
        self.draw_line(hdc, m_cx - 5, cy_mid, m_cx + 5, cy_mid, COL_TEXT);

        let x_cx = max_x + bw / 2;
        if IsZoomed(hwnd).as_bool() {
            self.draw_line(hdc, x_cx - 3, cy_mid - 5, x_cx + 5, cy_mid - 5, COL_TEXT);
            self.draw_line(hdc, x_cx + 5, cy_mid - 5, x_cx + 5, cy_mid + 3, COL_TEXT);
            self.draw_line(hdc, x_cx - 5, cy_mid - 3, x_cx + 3, cy_mid - 3, COL_TEXT);
            self.draw_line(hdc, x_cx + 3, cy_mid - 3, x_cx + 3, cy_mid + 5, COL_TEXT);
            self.draw_line(hdc, x_cx + 3, cy_mid + 5, x_cx - 5, cy_mid + 5, COL_TEXT);
            self.draw_line(hdc, x_cx - 5, cy_mid + 5, x_cx - 5, cy_mid - 3, COL_TEXT);
        } else {
            self.draw_line(hdc, x_cx - 5, cy_mid - 5, x_cx + 5, cy_mid - 5, COL_TEXT);
            self.draw_line(hdc, x_cx + 5, cy_mid - 5, x_cx + 5, cy_mid + 5, COL_TEXT);
            self.draw_line(hdc, x_cx + 5, cy_mid + 5, x_cx - 5, cy_mid + 5, COL_TEXT);
            self.draw_line(hdc, x_cx - 5, cy_mid + 5, x_cx - 5, cy_mid - 5, COL_TEXT);
        }

        let c_cx = close_x + bw / 2;
        self.draw_line(hdc, c_cx - 5, cy_mid - 5, c_cx + 5, cy_mid + 5, COL_TEXT);
        self.draw_line(hdc, c_cx + 5, cy_mid - 5, c_cx - 5, cy_mid + 5, COL_TEXT);

        // Sidebar
        let sb_w = self.px(164.0);
        self.fill_rect(hdc, 0, tb_h, sb_w, ch - tb_h, COL_SIDEBAR);
        self.fill_rect(hdc, sb_w, tb_h, 1, ch - tb_h, COL_BORDER);

        // Running badge
        self.fill_round(
            hdc,
            cw - self.px(92.0),
            tb_h + self.px(20.0),
            self.px(68.0),
            self.px(22.0),
            self.px(11.0),
            COL_BADGE_BG,
            COL_LIME,
        );
        self.draw_text(
            hdc,
            self.font_small,
            COL_LIME,
            cw - self.px(77.0),
            tb_h + self.px(24.0),
            "Running",
        );

        let navs = [
            (Page::General, "General"),
            (Page::Appearance, "Appearance"),
            (Page::Metrics, "Metrics"),
            (Page::Position, "Position"),
            (Page::Performance, "Performance"),
            (Page::About, "About"),
        ];
        for (i, (pg, lbl)) in navs.iter().enumerate() {
            let y = tb_h + self.px(18.0 + i as f32 * 38.0);
            let active = self.page == *pg;
            let x = self.px(12.0);
            let w = sb_w - self.px(24.0);
            let h = self.px(32.0);
            if active {
                self.fill_round(hdc, x, y, w, h, self.px(7.0), COL_CARD_ACTIVE, COL_BORDER);
                self.fill_round(
                    hdc,
                    x + 2,
                    y + self.px(8.0),
                    3,
                    self.px(16.0),
                    2,
                    COL_LIME,
                    COL_LIME,
                );
            }
            self.draw_text(
                hdc,
                if active {
                    self.font_bold
                } else {
                    self.font_body
                },
                if active { COL_LIME } else { COL_MUTED },
                x + self.px(14.0),
                y + self.px(8.0),
                lbl,
            );
            self.hits.push(HitZone {
                x,
                y,
                w,
                h,
                action: HitAction::Nav(*pg),
            });
        }

        // Sidebar footer version
        let ver_lbl = format!("FLICK {APP_VERSION}");
        self.draw_text(
            hdc,
            self.font_small,
            COL_MUTED,
            self.px(18.0),
            ch - self.px(26.0),
            &ver_lbl,
        );

        // Content area
        let cx = sb_w + self.px(28.0);
        let content_w = (cw - cx - self.px(24.0)).max(self.px(300.0));
        let mut cy = tb_h + self.px(20.0);

        match self.page {
            Page::General => {
                self.draw_text(hdc, self.font_h2, COL_TEXT, cx, cy, "General");
                cy += self.px(26.0);
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx,
                    cy,
                    "Startup & behavior",
                );
                cy += self.px(22.0);

                self.draw_switch_row(
                    hdc,
                    cx,
                    cy,
                    content_w,
                    "Start with Windows",
                    "Launch FLICK silently when you sign in (HKCU Run, no admin).",
                    self.autostart_on,
                    HitAction::ToggleAutostart,
                );
                cy += self.px(52.0);
                self.draw_switch_row(
                    hdc,
                    cx,
                    cy,
                    content_w,
                    "Start minimized",
                    "Keep Control Center closed when starting FLICK.",
                    self.cfg.start_minimized,
                    HitAction::ToggleStartMin,
                );
                cy += self.px(52.0);
                self.draw_switch_row(
                    hdc,
                    cx,
                    cy,
                    content_w,
                    "Auto-show in games",
                    "Show HUD automatically when a game foreground window is active.",
                    self.cfg.auto_show_in_games,
                    HitAction::ToggleAutoShowGames,
                );
                cy += self.px(50.0);
                self.draw_switch_row(
                    hdc,
                    cx,
                    cy,
                    content_w,
                    "Game activation toast",
                    "Show brief GPU/FPS toast on upper-right when a game starts.",
                    self.cfg.show_game_toast,
                    HitAction::ToggleGameToast,
                );
                cy += self.px(58.0);

                self.draw_text(hdc, self.font_bold, COL_TEXT, cx, cy, "Hotkeys");
                cy += self.px(24.0);
                let hk_rows = [
                    ("Toggle overlay", "Alt + Shift + F"),
                    ("Open Control Center", "Alt + Shift + C"),
                    ("Cycle layout", "Alt + Shift + P"),
                    ("Move / Snap overlay", "Alt + Shift + M"),
                ];
                for (lbl, key) in hk_rows {
                    self.draw_text(hdc, self.font_small, COL_MUTED, cx, cy, lbl);
                    self.draw_text(
                        hdc,
                        self.font_small,
                        COL_LIME,
                        cx + content_w - self.px(110.0),
                        cy,
                        key,
                    );
                    cy += self.px(20.0);
                }
            }
            Page::Appearance => {
                self.draw_text(hdc, self.font_h2, COL_TEXT, cx, cy, "Appearance");
                cy += self.px(26.0);
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx,
                    cy,
                    "Live changes apply automatically to your overlay.",
                );
                cy += self.px(24.0);

                let pv_h = self.px(78.0);
                self.fill_round(
                    hdc,
                    cx,
                    cy,
                    content_w,
                    pv_h,
                    self.px(10.0),
                    0x0A0C0F,
                    COL_BORDER,
                );
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx + self.px(16.0),
                    cy + self.px(12.0),
                    "LIVE PREVIEW  ·  SAMPLE DATA",
                );
                match self.cfg.layout {
                    LayoutPreset::Inline => {
                        let fps_col = if self.cfg.inline_lime_accent
                            || self.cfg.inline_preset == InlinePreset::Signature
                        {
                            COL_LIME
                        } else {
                            COL_TEXT
                        };
                        self.draw_text(
                            hdc,
                            self.font_hero,
                            fps_col,
                            cx + self.px(16.0),
                            cy + self.px(32.0),
                            "144 FPS",
                        );
                        self.draw_text(
                            hdc,
                            self.font_body,
                            COL_MUTED,
                            cx + self.px(128.0),
                            cy + self.px(40.0),
                            "|  GPU 96%  68°C  |  CPU 23%  |  RAM 9.7 GB",
                        );
                    }
                    LayoutPreset::Minimal => {
                        self.draw_text(
                            hdc,
                            self.font_hero,
                            COL_LIME,
                            cx + self.px(16.0),
                            cy + self.px(32.0),
                            "144",
                        );
                        self.draw_text(
                            hdc,
                            self.font_body,
                            COL_TEXT,
                            cx + self.px(74.0),
                            cy + self.px(40.0),
                            "FPS   |   6.9 ms  Frametime",
                        );
                    }
                    LayoutPreset::Vertical => {
                        self.draw_text(
                            hdc,
                            self.font_hero,
                            COL_LIME,
                            cx + self.px(16.0),
                            cy + self.px(32.0),
                            "144",
                        );
                        self.draw_text(
                            hdc,
                            self.font_body,
                            COL_TEXT,
                            cx + self.px(74.0),
                            cy + self.px(40.0),
                            "FPS   ·   1% Low 112   ·   GPU 96% bar",
                        );
                    }
                    _ => {
                        self.draw_text(
                            hdc,
                            self.font_hero,
                            COL_LIME,
                            cx + self.px(16.0),
                            cy + self.px(32.0),
                            "144",
                        );
                        self.draw_text(
                            hdc,
                            self.font_body,
                            COL_TEXT,
                            cx + self.px(76.0),
                            cy + self.px(40.0),
                            "FPS   |   112 1% Low   96% GPU   23% CPU",
                        );
                    }
                }
                cy += pv_h + self.px(18.0);

                self.draw_text(hdc, self.font_bold, COL_TEXT, cx, cy, "HUD Layout");
                cy += self.px(22.0);
                let lw = (content_w - self.px(24.0)) / 4;
                self.draw_pill_btn(
                    hdc,
                    cx,
                    cy,
                    lw,
                    self.px(34.0),
                    "Inline",
                    self.cfg.layout == LayoutPreset::Inline,
                    HitAction::Layout(LayoutPreset::Inline),
                );
                self.draw_pill_btn(
                    hdc,
                    cx + lw + self.px(8.0),
                    cy,
                    lw,
                    self.px(34.0),
                    "Minimal",
                    self.cfg.layout == LayoutPreset::Minimal,
                    HitAction::Layout(LayoutPreset::Minimal),
                );
                self.draw_pill_btn(
                    hdc,
                    cx + (lw + self.px(8.0)) * 2,
                    cy,
                    lw,
                    self.px(34.0),
                    "Compact",
                    self.cfg.layout == LayoutPreset::Compact,
                    HitAction::Layout(LayoutPreset::Compact),
                );
                self.draw_pill_btn(
                    hdc,
                    cx + (lw + self.px(8.0)) * 3,
                    cy,
                    lw,
                    self.px(34.0),
                    "Vertical",
                    self.cfg.layout == LayoutPreset::Vertical,
                    HitAction::Layout(LayoutPreset::Vertical),
                );
                cy += self.px(48.0);

                if self.cfg.layout == LayoutPreset::Inline {
                    self.draw_text(
                        hdc,
                        self.font_bold,
                        COL_TEXT,
                        cx,
                        cy,
                        "Inline Preset & Style",
                    );
                    cy += self.px(22.0);
                    self.draw_pill_btn(
                        hdc,
                        cx,
                        cy,
                        self.px(96.0),
                        self.px(32.0),
                        "Signature",
                        self.cfg.inline_preset == InlinePreset::Signature,
                        HitAction::InlinePreset(InlinePreset::Signature),
                    );
                    self.draw_pill_btn(
                        hdc,
                        cx + self.px(104.0),
                        cy,
                        self.px(92.0),
                        self.px(32.0),
                        "Essential",
                        self.cfg.inline_preset == InlinePreset::Essential,
                        HitAction::InlinePreset(InlinePreset::Essential),
                    );
                    self.draw_pill_btn(
                        hdc,
                        cx + self.px(204.0),
                        cy,
                        self.px(64.0),
                        self.px(32.0),
                        "Full",
                        self.cfg.inline_preset == InlinePreset::Full,
                        HitAction::InlinePreset(InlinePreset::Full),
                    );
                    self.draw_pill_btn(
                        hdc,
                        cx + self.px(276.0),
                        cy,
                        self.px(78.0),
                        self.px(32.0),
                        "Lime",
                        self.cfg.inline_lime_accent,
                        HitAction::ToggleLime,
                    );
                    self.draw_pill_btn(
                        hdc,
                        cx + self.px(362.0),
                        cy,
                        self.px(82.0),
                        self.px(32.0),
                        "Shadow",
                        self.cfg.inline_outline,
                        HitAction::ToggleShadow,
                    );
                    cy += self.px(46.0);
                }

                // Visual Backdrop Opacity bar
                let op_label = format!("Backdrop opacity  ({}%)", self.cfg.inline_bg_opacity_pct);
                self.draw_text(hdc, self.font_small, COL_MUTED, cx, cy, &op_label);
                let bar_y = cy + self.px(20.0);
                let bar_w = content_w - self.px(110.0);
                self.fill_round(
                    hdc,
                    cx,
                    bar_y,
                    bar_w,
                    self.px(6.0),
                    self.px(3.0),
                    COL_SWITCH_OFF,
                    COL_SWITCH_OFF,
                );
                let fw = ((bar_w as f32) * (self.cfg.inline_bg_opacity_pct as f32 / 100.0)).round()
                    as i32;
                if fw > 0 {
                    self.fill_round(
                        hdc,
                        cx,
                        bar_y,
                        fw.max(6),
                        self.px(6.0),
                        self.px(3.0),
                        COL_LIME,
                        COL_LIME,
                    );
                }
                self.draw_pill_btn(
                    hdc,
                    cx + bar_w + self.px(14.0),
                    bar_y - self.px(11.0),
                    self.px(42.0),
                    self.px(28.0),
                    "-",
                    false,
                    HitAction::OpacityDelta(-10),
                );
                self.draw_pill_btn(
                    hdc,
                    cx + bar_w + self.px(62.0),
                    bar_y - self.px(11.0),
                    self.px(42.0),
                    self.px(28.0),
                    "+",
                    false,
                    HitAction::OpacityDelta(10),
                );
                cy += self.px(44.0);

                let sc_label = format!("Scale {}%", self.cfg.scale_pct);
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx,
                    cy + self.px(6.0),
                    &sc_label,
                );
                self.draw_pill_btn(
                    hdc,
                    cx + self.px(88.0),
                    cy,
                    self.px(36.0),
                    self.px(28.0),
                    "-",
                    false,
                    HitAction::ScaleDelta(-10),
                );
                self.draw_pill_btn(
                    hdc,
                    cx + self.px(130.0),
                    cy,
                    self.px(36.0),
                    self.px(28.0),
                    "+",
                    false,
                    HitAction::ScaleDelta(10),
                );
                let sep_lbl = match self.cfg.inline_separator {
                    InlineSeparator::Pipe => "Sep: |",
                    InlineSeparator::Dot => "Sep: ·",
                    InlineSeparator::Space => "Sep: sp",
                };
                self.draw_pill_btn(
                    hdc,
                    cx + self.px(184.0),
                    cy,
                    self.px(86.0),
                    self.px(28.0),
                    sep_lbl,
                    false,
                    HitAction::SepCycle,
                );
            }
            Page::Metrics => {
                self.draw_text(hdc, self.font_h2, COL_TEXT, cx, cy, "Metrics");
                cy += self.px(26.0);
                self.draw_text(hdc, self.font_small, COL_MUTED, cx, cy, "Toggle visible metrics for Inline, Compact & Vertical. Unavailable sensors display --.");
                cy += self.px(30.0);
                let col_w = (content_w - self.px(14.0)) / 2;
                for (i, m) in MetricId::ALL.iter().enumerate() {
                    let col = (i % 2) as i32;
                    let row = (i / 2) as i32;
                    let bx = cx + col * (col_w + self.px(14.0));
                    let by = cy + row * self.px(44.0);
                    let on = self.cfg.visible_metrics.contains(m);
                    self.draw_pill_btn(
                        hdc,
                        bx,
                        by,
                        col_w,
                        self.px(34.0),
                        m.label(),
                        on,
                        HitAction::ToggleMetric(i),
                    );
                }
            }
            Page::Position => {
                self.draw_text(hdc, self.font_h2, COL_TEXT, cx, cy, "Position & Display");
                cy += self.px(26.0);
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx,
                    cy,
                    "Right anchors grow inward left. Alt+Shift+M drags HUD directly.",
                );
                cy += self.px(26.0);

                let mon_w = content_w;
                let mon_h = self.px(138.0);
                self.fill_round(
                    hdc,
                    cx,
                    cy,
                    mon_w,
                    mon_h,
                    self.px(10.0),
                    0x0A0C0F,
                    COL_BORDER,
                );
                self.draw_line(
                    hdc,
                    cx + mon_w / 2,
                    cy + 8,
                    cx + mon_w / 2,
                    cy + mon_h - 8,
                    0x1E232B,
                );
                self.draw_line(
                    hdc,
                    cx + 8,
                    cy + mon_h / 2,
                    cx + mon_w - 8,
                    cy + mon_h / 2,
                    0x1E232B,
                );
                let pill_w = self.px(124.0);
                let pill_h = self.px(22.0);
                let mx_p = ((self.cfg.margin_x_dip as f32) * 0.28 * self.dpi).round() as i32;
                let my_p = ((self.cfg.margin_y_dip as f32) * 0.28 * self.dpi).round() as i32;
                let (px_i, py_i) = self.cfg.anchor.place(
                    cx + 6,
                    cy + 6,
                    cx + mon_w - 6,
                    cy + mon_h - 6,
                    pill_w,
                    pill_h,
                    mx_p,
                    my_p,
                );
                self.fill_round(
                    hdc,
                    px_i,
                    py_i,
                    pill_w,
                    pill_h,
                    self.px(5.0),
                    COL_CARD_ACTIVE,
                    COL_LIME,
                );
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_LIME,
                    px_i + self.px(10.0),
                    py_i + self.px(4.0),
                    "144 FPS · GPU 96%",
                );
                cy += mon_h + self.px(18.0);

                self.draw_text(hdc, self.font_bold, COL_TEXT, cx, cy, "Anchor Point");
                let cell = self.px(32.0);
                let gap = self.px(5.0);
                let gx = cx;
                let gy = cy + self.px(24.0);
                for (i, a) in Anchor::ALL.iter().enumerate() {
                    let col = (i % 3) as i32;
                    let row = (i / 3) as i32;
                    self.draw_pill_btn(
                        hdc,
                        gx + col * (cell + gap),
                        gy + row * (cell + gap),
                        cell,
                        cell,
                        a.symbol(),
                        self.cfg.anchor == *a,
                        HitAction::SetAnchor(*a),
                    );
                }

                let ox = gx + 3 * (cell + gap) + self.px(24.0);
                let mxl = format!("Horizontal margin: {} DIP", self.cfg.margin_x_dip);
                let myl = format!("Vertical margin: {} DIP", self.cfg.margin_y_dip);
                self.draw_text(hdc, self.font_small, COL_TEXT, ox, gy + self.px(4.0), &mxl);
                self.draw_pill_btn(
                    hdc,
                    ox + self.px(190.0),
                    gy - 2,
                    self.px(34.0),
                    self.px(26.0),
                    "-",
                    false,
                    HitAction::MarginXDelta(-4),
                );
                self.draw_pill_btn(
                    hdc,
                    ox + self.px(230.0),
                    gy - 2,
                    self.px(34.0),
                    self.px(26.0),
                    "+",
                    false,
                    HitAction::MarginXDelta(4),
                );

                self.draw_text(hdc, self.font_small, COL_TEXT, ox, gy + self.px(42.0), &myl);
                self.draw_pill_btn(
                    hdc,
                    ox + self.px(190.0),
                    gy + self.px(36.0),
                    self.px(34.0),
                    self.px(26.0),
                    "-",
                    false,
                    HitAction::MarginYDelta(-4),
                );
                self.draw_pill_btn(
                    hdc,
                    ox + self.px(230.0),
                    gy + self.px(36.0),
                    self.px(34.0),
                    self.px(26.0),
                    "+",
                    false,
                    HitAction::MarginYDelta(4),
                );

                self.draw_pill_btn(
                    hdc,
                    ox,
                    gy + self.px(74.0),
                    self.px(136.0),
                    self.px(28.0),
                    "Reset Position",
                    false,
                    HitAction::ResetPosition,
                );
            }
            Page::Performance => {
                self.draw_text(hdc, self.font_h2, COL_TEXT, cx, cy, "Performance");
                cy += self.px(26.0);
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx,
                    cy,
                    "Plain-language resource profiles & display cadence.",
                );
                cy += self.px(26.0);
                let profs = [
                    (
                        ResourceProfile::Lite,
                        "Lite  ·  CPU & RAM only (lowest memory, zero GPU wake)",
                    ),
                    (
                        ResourceProfile::Balanced,
                        "Balanced  ·  FPS + essential GPU/CPU/RAM (recommended)",
                    ),
                    (
                        ResourceProfile::Advanced,
                        "Advanced  ·  Adds GPU temp/clock/power (higher memory)",
                    ),
                ];
                for (p, desc) in profs {
                    self.draw_pill_btn(
                        hdc,
                        cx,
                        cy,
                        content_w,
                        self.px(40.0),
                        desc,
                        self.cfg.profile == p,
                        HitAction::Profile(p),
                    );
                    cy += self.px(48.0);
                }
                cy += self.px(6.0);
                self.draw_switch_row(
                    hdc,
                    cx,
                    cy,
                    content_w,
                    "Battery dGPU protection",
                    "Skip discrete GPU sensor queries while running on battery.",
                    self.cfg.avoid_dgpu_on_battery,
                    HitAction::ToggleBatteryGuard,
                );
                cy += self.px(66.0);
                self.draw_text(
                    hdc,
                    self.font_bold,
                    COL_TEXT,
                    cx,
                    cy,
                    "Display Refresh Cadence",
                );
                cy += self.px(24.0);
                self.draw_pill_btn(
                    hdc,
                    cx,
                    cy,
                    self.px(88.0),
                    self.px(32.0),
                    "1 Hz",
                    self.cfg.update_hz == 1,
                    HitAction::SetHz(1),
                );
                self.draw_pill_btn(
                    hdc,
                    cx + self.px(96.0),
                    cy,
                    self.px(88.0),
                    self.px(32.0),
                    "2 Hz",
                    self.cfg.update_hz == 2,
                    HitAction::SetHz(2),
                );
                self.draw_pill_btn(
                    hdc,
                    cx + self.px(192.0),
                    cy,
                    self.px(88.0),
                    self.px(32.0),
                    "4 Hz",
                    self.cfg.update_hz == 4,
                    HitAction::SetHz(4),
                );
                self.draw_pill_btn(
                    hdc,
                    cx + self.px(288.0),
                    cy,
                    self.px(88.0),
                    self.px(32.0),
                    "10 Hz",
                    self.cfg.update_hz == 10,
                    HitAction::SetHz(10),
                );
            }
            Page::About => {
                self.draw_text(hdc, self.font_h2, COL_TEXT, cx, cy, "About FLICK");
                cy += self.px(26.0);
                let sub = format!("FLICK {APP_VERSION}  ·  Performance, without the overhead.");
                self.draw_text(hdc, self.font_small, COL_MUTED, cx, cy, &sub);
                cy += self.px(28.0);

                self.fill_round(
                    hdc,
                    cx,
                    cy,
                    content_w,
                    self.px(136.0),
                    self.px(10.0),
                    COL_CARD,
                    COL_BORDER,
                );
                self.draw_text(
                    hdc,
                    self.font_bold,
                    COL_TEXT,
                    cx + self.px(16.0),
                    cy + self.px(14.0),
                    "Verified Local-Only Telemetry",
                );
                let pin_short = &EXPECTED_PRESENTMON_SHA256[..16];
                let pm_line = format!("PresentMon v2.6.1 (MIT) · SHA-256 pinned ({pin_short}...)");
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_LIME,
                    cx + self.px(16.0),
                    cy + self.px(38.0),
                    &pm_line,
                );
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx + self.px(16.0),
                    cy + self.px(60.0),
                    &format!("FPS Engine: {}", self.diag.fps_status),
                );
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx + self.px(16.0),
                    cy + self.px(80.0),
                    &format!("GPU Sensor: {}", self.diag.gpu_status),
                );
                let game_line = if self.diag.active_game.is_empty() {
                    "Active Target: Waiting for game / 3D app".to_string()
                } else {
                    format!("Active Target: {}", self.diag.active_game)
                };
                self.draw_text(
                    hdc,
                    self.font_small,
                    COL_MUTED,
                    cx + self.px(16.0),
                    cy + self.px(100.0),
                    &game_line,
                );
                cy += self.px(154.0);

                self.draw_pill_btn(
                    hdc,
                    cx,
                    cy,
                    self.px(168.0),
                    self.px(36.0),
                    "Export Diagnostics",
                    false,
                    HitAction::ExportDiagnostics,
                );
                self.draw_pill_btn(
                    hdc,
                    cx + self.px(180.0),
                    cy,
                    self.px(158.0),
                    self.px(36.0),
                    "Restore Defaults",
                    false,
                    HitAction::RestoreDefaults,
                );
                cy += self.px(48.0);
                if !self.status_msg.is_empty() {
                    self.draw_text(hdc, self.font_small, COL_LIME, cx, cy, &self.status_msg);
                }
            }
        }

        if !IsZoomed(hwnd).as_bool() {
            let pen = CreatePen(PS_SOLID, 1, bgr(COL_BORDER));
            let op = SelectObject(hdc, pen.into());
            let _ = MoveToEx(hdc, 0, 0, None);
            let _ = LineTo(hdc, cw - 1, 0);
            let _ = LineTo(hdc, cw - 1, ch - 1);
            let _ = LineTo(hdc, 0, ch - 1);
            let _ = LineTo(hdc, 0, 0);
            SelectObject(hdc, op);
            let _ = DeleteObject(pen.into());
        }
    }

    fn export_diagnostics(&mut self) {
        let Some(base) = std::env::var_os("APPDATA") else {
            self.status_msg = "APPDATA unavailable.".into();
            return;
        };
        let path = std::path::PathBuf::from(base)
            .join("flick")
            .join("diagnostic.txt");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = build_diagnostic_report(APP_VERSION, &self.cfg, self.autostart_on, &self.diag);
        match std::fs::write(&path, body) {
            Ok(()) => self.status_msg = "Saved diagnostic.txt (safe to share — redacted)".into(),
            Err(e) => self.status_msg = format!("Export failed: {e}"),
        }
    }

    fn on_click(&mut self, x: i32, y: i32) -> bool {
        let Some(action) = self
            .hits
            .iter()
            .find(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
            .map(|h| h.action)
        else {
            return false;
        };

        let mut cfg_changed = false;
        match action {
            HitAction::Nav(p) => {
                self.page = p;
                self.status_msg.clear();
            }
            HitAction::ToggleAutostart => {
                let target = !self.autostart_on;
                match autostart::set_enabled(target) {
                    Ok(()) => self.autostart_on = target,
                    Err(e) => self.status_msg = e,
                }
            }
            HitAction::ToggleStartMin => {
                self.cfg.start_minimized = !self.cfg.start_minimized;
                cfg_changed = true;
            }
            HitAction::ToggleAutoShowGames => {
                self.cfg.auto_show_in_games = !self.cfg.auto_show_in_games;
                cfg_changed = true;
            }
            HitAction::ToggleGameToast => {
                self.cfg.show_game_toast = !self.cfg.show_game_toast;
                cfg_changed = true;
            }
            HitAction::ToggleBatteryGuard => {
                self.cfg.avoid_dgpu_on_battery = !self.cfg.avoid_dgpu_on_battery;
                cfg_changed = true;
            }
            HitAction::Layout(l) => {
                self.cfg.layout = l;
                cfg_changed = true;
            }
            HitAction::InlinePreset(ip) => {
                self.cfg.layout = LayoutPreset::Inline;
                self.cfg.apply_inline_preset(ip);
                cfg_changed = true;
            }
            HitAction::ToggleLime => {
                self.cfg.inline_lime_accent = !self.cfg.inline_lime_accent;
                cfg_changed = true;
            }
            HitAction::ToggleShadow => {
                self.cfg.inline_outline = !self.cfg.inline_outline;
                cfg_changed = true;
            }
            HitAction::SepCycle => {
                self.cfg.inline_separator = self.cfg.inline_separator.next();
                cfg_changed = true;
            }
            HitAction::OpacityDelta(d) => {
                let next = (self.cfg.inline_bg_opacity_pct as i16 + d as i16).clamp(0, 100) as u8;
                self.cfg.inline_bg_opacity_pct = next;
                self.cfg.opacity_pct = next;
                cfg_changed = true;
            }
            HitAction::ScaleDelta(d) => {
                self.cfg.scale_pct = (self.cfg.scale_pct as i32 + d as i32).clamp(80, 160) as u16;
                cfg_changed = true;
            }
            HitAction::ToggleMetric(i) => {
                let m = MetricId::ALL[i];
                if self.cfg.visible_metrics.contains(&m) {
                    self.cfg.visible_metrics.retain(|&x| x != m);
                } else {
                    self.cfg.visible_metrics.push(m);
                }
                self.cfg.sanitize();
                cfg_changed = true;
            }
            HitAction::Profile(p) => {
                self.cfg.profile = p;
                cfg_changed = true;
            }
            HitAction::SetHz(hz) => {
                self.cfg.update_hz = hz;
                cfg_changed = true;
            }
            HitAction::SetAnchor(a) => {
                self.cfg.anchor = a;
                self.cfg.inline_anchor_right =
                    matches!(a, Anchor::TopRight | Anchor::MidRight | Anchor::BottomRight);
                cfg_changed = true;
            }
            HitAction::MarginXDelta(d) => {
                self.cfg.margin_x_dip = (self.cfg.margin_x_dip + d).clamp(0, 200);
                cfg_changed = true;
            }
            HitAction::MarginYDelta(d) => {
                self.cfg.margin_y_dip = (self.cfg.margin_y_dip + d).clamp(0, 200);
                cfg_changed = true;
            }
            HitAction::ResetPosition => {
                let m = self.cfg.layout.default_margin_dip();
                self.cfg.anchor = Anchor::TopRight;
                self.cfg.margin_x_dip = m;
                self.cfg.margin_y_dip = m;
                self.cfg.inline_anchor_right = true;
                cfg_changed = true;
            }
            HitAction::ExportDiagnostics => self.export_diagnostics(),
            HitAction::RestoreDefaults => {
                self.cfg = FlickConfig::default();
                self.status_msg = "Defaults restored.".into();
                cfg_changed = true;
            }
        }
        if cfg_changed {
            let _ = self.cfg.save();
            self.actions
                .push(PanelAction::ConfigChanged(self.cfg.clone()));
        }
        true
    }
}

unsafe fn mk_font(px: i32, weight: i32) -> HFONT {
    CreateFontW(
        -px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        FONT_CHARSET(0),
        FONT_OUTPUT_PRECISION(0),
        FONT_CLIP_PRECISION(0),
        FONT_QUALITY(5),
        0,
        w!("Segoe UI"),
    )
}

unsafe extern "system" fn panel_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCPAINT => LRESULT(0),
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize.x = 680;
            mmi.ptMinTrackSize.y = 430;
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                mmi.ptMaxPosition.x = mi.rcWork.left - mi.rcMonitor.left;
                mmi.ptMaxPosition.y = mi.rcWork.top - mi.rcMonitor.top;
                mmi.ptMaxSize.x = mi.rcWork.right - mi.rcWork.left;
                mmi.ptMaxSize.y = mi.rcWork.bottom - mi.rcWork.top;
            }
            LRESULT(0)
        }
        WM_SIZE => {
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PanelState;
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let mut wr = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);
            if !IsZoomed(hwnd).as_bool() {
                let left = pt.x - wr.left < RESIZE_BORDER;
                let right = wr.right - pt.x < RESIZE_BORDER;
                let top = pt.y - wr.top < RESIZE_BORDER;
                let bottom = wr.bottom - pt.y < RESIZE_BORDER;
                if top && left {
                    return LRESULT(HTTOPLEFT as isize);
                }
                if top && right {
                    return LRESULT(HTTOPRIGHT as isize);
                }
                if bottom && left {
                    return LRESULT(HTBOTTOMLEFT as isize);
                }
                if bottom && right {
                    return LRESULT(HTBOTTOMRIGHT as isize);
                }
                if left {
                    return LRESULT(HTLEFT as isize);
                }
                if right {
                    return LRESULT(HTRIGHT as isize);
                }
                if top {
                    return LRESULT(HTTOP as isize);
                }
                if bottom {
                    return LRESULT(HTBOTTOM as isize);
                }
            }
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let (tb_h, bw) = if !ptr.is_null() {
                ((*ptr).titlebar_h(), (*ptr).win_btn_w())
            } else {
                (38, 44)
            };
            if pt.y >= 0 && pt.y < tb_h {
                if pt.x >= rc.right - bw {
                    return LRESULT(HTCLOSE as isize);
                }
                if pt.x >= rc.right - bw * 2 {
                    return LRESULT(HTMAXBUTTON as isize);
                }
                if pt.x >= rc.right - bw * 3 {
                    return LRESULT(HTMINBUTTON as isize);
                }
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_NCMOUSEMOVE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PanelState;
            if !ptr.is_null() {
                let next = match wparam.0 as u32 {
                    HTMINBUTTON => HoverBtn::Min,
                    HTMAXBUTTON => HoverBtn::Max,
                    HTCLOSE => HoverBtn::Close,
                    _ => HoverBtn::None,
                };
                if (*ptr).hover_btn != next {
                    (*ptr).hover_btn = next;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCLBUTTONDOWN => match wparam.0 as u32 {
            HTMINBUTTON => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
                LRESULT(0)
            }
            HTMAXBUTTON => {
                let _ = ShowWindow(
                    hwnd,
                    if IsZoomed(hwnd).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
                LRESULT(0)
            }
            HTCLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        },
        WM_MOUSEMOVE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PanelState;
            if !ptr.is_null() && (*ptr).hover_btn != HoverBtn::None {
                (*ptr).hover_btn = HoverBtn::None;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let screen_dc = BeginPaint(hwnd, &mut ps);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PanelState;
            if !ptr.is_null() {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let cw = (rc.right - rc.left).max(1);
                let ch = (rc.bottom - rc.top).max(1);
                let mem_dc = CreateCompatibleDC(Some(screen_dc));
                let bmp = CreateCompatibleBitmap(screen_dc, cw, ch);
                let old_bmp = SelectObject(mem_dc, bmp.into());
                (*ptr).paint(hwnd, mem_dc);
                let _ = BitBlt(screen_dc, 0, 0, cw, ch, Some(mem_dc), 0, 0, SRCCOPY);
                SelectObject(mem_dc, old_bmp);
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(mem_dc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PanelState;
            if !ptr.is_null() {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if (*ptr).on_click(x, y) {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PanelState;
            if !ptr.is_null() {
                let st = Box::from_raw(ptr);
                for f in [
                    st.font_title,
                    st.font_h2,
                    st.font_body,
                    st.font_bold,
                    st.font_small,
                    st.font_hero,
                ] {
                    if !f.is_invalid() {
                        let _ = DeleteObject(f.into());
                    }
                }
                if !st.hicon_big.is_invalid() {
                    let _ = DestroyIcon(st.hicon_big);
                }
                if !st.hicon_small.is_invalid() {
                    let _ = DestroyIcon(st.hicon_small);
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub struct ControlPanel {
    pub hwnd: HWND,
}

impl ControlPanel {
    pub fn open(cfg: &FlickConfig) -> windows::core::Result<Self> {
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
            let class_name = w!("FlickControlCenter10");
            let hicon_big = LoadImageW(
                Some(hinst),
                PCWSTR(1 as *const u16),
                IMAGE_ICON,
                32,
                32,
                LR_DEFAULTCOLOR,
            )
            .map(|h| HICON(h.0))
            .unwrap_or_default();
            let hicon_small = LoadImageW(
                Some(hinst),
                PCWSTR(1 as *const u16),
                IMAGE_ICON,
                16,
                16,
                LR_DEFAULTCOLOR,
            )
            .map(|h| HICON(h.0))
            .unwrap_or_default();

            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(panel_wnd_proc),
                hInstance: hinst,
                hIcon: hicon_big,
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                Default::default(),
                class_name,
                w!("FLICK Control Center"),
                WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU,
                140,
                110,
                700,
                456,
                None,
                None,
                Some(hinst),
                None,
            )?;
            if !hicon_big.is_invalid() {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(hicon_big.0 as isize)),
                );
            }
            if !hicon_small.is_invalid() {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(hicon_small.0 as isize)),
                );
            }
            let dark: u32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const _,
                std::mem::size_of::<u32>() as u32,
            );
            let round: u32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &round as *const _ as *const _,
                std::mem::size_of::<u32>() as u32,
            );
            let border_bgr: u32 = 0x0036_2C26;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(DWMWA_BORDER_COLOR.0),
                &border_bgr as *const _ as *const _,
                std::mem::size_of::<u32>() as u32,
            );

            let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            let state = Box::new(PanelState {
                cfg: cfg.clone(),
                page: Page::General,
                hover_btn: HoverBtn::None,
                autostart_on: autostart::is_enabled(),
                status_msg: String::new(),
                diag: RuntimeDiagnostics {
                    fps_status: "Idle".into(),
                    gpu_status: "Idle".into(),
                    ..Default::default()
                },
                actions: Vec::new(),
                hits: Vec::with_capacity(28),
                dpi,
                font_title: mk_font((14.0 * dpi) as i32, 700),
                font_h2: mk_font((20.0 * dpi) as i32, 700),
                font_body: mk_font((12.5 * dpi) as i32, 400),
                font_bold: mk_font((12.5 * dpi) as i32, 600),
                font_small: mk_font((11.0 * dpi) as i32, 400),
                font_hero: mk_font((24.0 * dpi) as i32, 700),
                hicon_big,
                hicon_small,
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            let _ = ShowWindow(hwnd, SW_SHOW);
            Ok(Self { hwnd })
        }
    }

    pub fn is_alive(&self) -> bool {
        unsafe { IsWindow(Some(self.hwnd)).as_bool() }
    }

    pub fn update_diagnostics(&self, next: RuntimeDiagnostics) {
        if !self.is_alive() {
            return;
        }
        unsafe {
            let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut PanelState;
            if ptr.is_null() {
                return;
            }
            let st = &mut *ptr;
            let changed = st.diag.fps_status != next.fps_status
                || st.diag.gpu_status != next.gpu_status
                || st.diag.active_game != next.active_game;
            st.diag = next;
            if changed && st.page == Page::About {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn drain_actions(&self) -> Vec<PanelAction> {
        if !self.is_alive() {
            return vec![PanelAction::Closed];
        }
        unsafe {
            let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut PanelState;
            if ptr.is_null() {
                return Vec::new();
            }
            let st = &mut *ptr;
            std::mem::take(&mut st.actions)
        }
    }
}

impl Drop for ControlPanel {
    fn drop(&mut self) {
        if self.is_alive() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
