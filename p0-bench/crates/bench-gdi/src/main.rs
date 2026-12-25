use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen, CreateRoundRectRgn,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRgn, FrameRgn, GetDC,
    ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER,
    FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, HBITMAP, HDC, HGDIOBJ,
    PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, PostQuitMessage,
    RegisterClassW, SetLayeredWindowAttributes, ShowWindow, TranslateMessage, UpdateLayeredWindow,
    LWA_ALPHA, MSG, PM_REMOVE, SW_SHOWNA, ULW_ALPHA, WM_DESTROY, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const W: i32 = 520;
const H: i32 = 44;

fn parse_arg(flag: &str, default: u64) -> u64 {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .and_then(|pair| pair[1].parse::<u64>().ok())
        .unwrap_or(default)
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() -> windows::core::Result<()> {
    let t0 = Instant::now();
    let hz = parse_arg("--hz", 4).max(1);
    let dur_secs = parse_arg("--duration", 10).max(1);
    let interval = Duration::from_micros(1_000_000 / hz);

    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("FlickBenchGdi");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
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
            w!("FLICK Bench GDI"),
            WS_POPUP,
            32,
            32,
            W,
            H,
            None,
            None,
            Some(hinst),
            None,
        )?;

        let screen_dc = GetDC(None);
        let mem_dc: HDC = CreateCompatibleDC(Some(screen_dc));
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W,
                biHeight: -H, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = ptr::null_mut();
        let hbmp: HBITMAP = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let old_bmp = SelectObject(mem_dc, hbmp.into());

        let font = CreateFontW(
            -14,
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
            FONT_QUALITY(5), // CLEARTYPE_QUALITY
            0,
            w!("Consolas"),
        );
        let old_font = SelectObject(mem_dc, font.into());
        let bg_brush = CreateSolidBrush(COLORREF(0x0017110F)); // #0F1117 in BGR
        let border_brush = CreateSolidBrush(COLORREF(0x003A322C));
        let rgn = CreateRoundRectRgn(0, 0, W, H, 14, 14);
        SetBkMode(mem_dc, TRANSPARENT);
        SetTextColor(mem_dc, COLORREF(0x00F5F1F1));

        ShowWindow(hwnd, SW_SHOWNA);
        let startup_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let dst_pt = POINT { x: 32, y: 32 };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE { cx: W, cy: H };
        let pixel_slice = std::slice::from_raw_parts_mut(bits as *mut u32, (W * H) as usize);

        let mut samples = Vec::new();
        let end = Instant::now() + Duration::from_secs(dur_secs);
        let mut frame: u32 = 0;
        let mut msg = MSG::default();

        while Instant::now() < end {
            let f_start = Instant::now();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            // Clear to transparent
            pixel_slice.fill(0);
            FillRgn(mem_dc, rgn, bg_brush);
            FrameRgn(mem_dc, rgn, border_brush, 1, 1);

            let fps = 144 + (frame % 6);
            let cpu = 30 + (frame % 9);
            let gpu = 84 + (frame % 6);
            let temp = 66 + (frame % 5);
            let text = format!(
                "FPS {:>3}  |  1% 112  |  6.9ms  |  CPU {:>2}%  |  GPU {:>2}%  |  {}°C  |  9.2G",
                fps, cpu, gpu, temp
            );
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rect = windows::Win32::Foundation::RECT {
                left: 8,
                top: 0,
                right: W - 8,
                bottom: H,
            };
            DrawTextW(
                mem_dc,
                &mut wide,
                &mut rect,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER,
            );

            // Force non-zero alpha on drawn pill pixels for UpdateLayeredWindow premultiplied ARGB.
            // Background pixels inside rounded rect get alpha 0xD8 (85%), text gets 0xFF.
            for px in pixel_slice.iter_mut() {
                let v = *px;
                if v != 0 && (v >> 24) == 0 {
                    let r = ((v >> 16) & 0xFF) as u32;
                    let g = ((v >> 8) & 0xFF) as u32;
                    let b = (v & 0xFF) as u32;
                    let a = 0xD8u32;
                    let pr = (r * a) / 255;
                    let pg = (g * a) / 255;
                    let pb = (b * a) / 255;
                    *px = (a << 24) | (pr << 16) | (pg << 8) | pb;
                }
            }

            let _ = UpdateLayeredWindow(
                hwnd,
                Some(screen_dc),
                Some(&dst_pt),
                Some(&sz),
                Some(mem_dc),
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );

            samples.push(f_start.elapsed().as_secs_f64() * 1000.0);
            frame += 1;

            let spent = f_start.elapsed();
            if spent < interval {
                std::thread::sleep(interval - spent);
            }
        }

        // Suppress unused import warnings from earlier template
        let _ = (BeginPaint, EndPaint, CreatePen, PS_SOLID, SetLayeredWindowAttributes, LWA_ALPHA, PAINTSTRUCT::default(), HGDIOBJ::default());

        SelectObject(mem_dc, old_font);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(rgn.into());
        let _ = DeleteObject(bg_brush.into());
        let _ = DeleteObject(border_brush.into());
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);

        samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let avg: f64 = samples.iter().sum::<f64>() / samples.len().max(1) as f64;
        let p95 = samples
            .get(((samples.len() as f64) * 0.95) as usize)
            .copied()
            .unwrap_or(avg);
        println!(
            "renderer=gdi hz={} frames={} startup_ms={:.2} avg_frame_ms={:.3} p95_frame_ms={:.3}",
            hz,
            samples.len(),
            startup_ms,
            avg,
            p95
        );
    }
    Ok(())
}
