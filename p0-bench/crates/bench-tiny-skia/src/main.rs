use fontdue::{Font, FontSettings};
use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, PostQuitMessage,
    RegisterClassW, ShowWindow, TranslateMessage, UpdateLayeredWindow, MSG, PM_REMOVE, SW_SHOWNA,
    ULW_ALPHA, WM_DESTROY, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const W: u32 = 520;
const H: u32 = 44;

fn parse_arg(flag: &str, default: u64) -> u64 {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .and_then(|pair| pair[1].parse::<u64>().ok())
        .unwrap_or(default)
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let k = 0.55228475 * r;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn draw_text(pixmap: &mut Pixmap, font: &Font, text: &str, start_x: f32, baseline_y: f32, px_size: f32) {
    let width = pixmap.width() as i32;
    let height = pixmap.height() as i32;
    let data = pixmap.data_mut();
    let mut pen_x = start_x;
    for ch in text.chars() {
        let (metrics, bitmap) = font.rasterize(ch, px_size);
        let gx = pen_x.round() as i32 + metrics.xmin;
        let gy = baseline_y.round() as i32 - metrics.height as i32 - metrics.ymin;
        for row in 0..metrics.height {
            let py = gy + row as i32;
            if py < 0 || py >= height {
                continue;
            }
            for col in 0..metrics.width {
                let px = gx + col as i32;
                if px < 0 || px >= width {
                    continue;
                }
                let cov = bitmap[row * metrics.width + col] as f32 / 255.0;
                if cov <= 0.0 {
                    continue;
                }
                let idx = ((py * width + px) * 4) as usize;
                // Premultiplied RGBA blend with #F1F5F9
                let sr = 241.0 / 255.0 * cov;
                let sg = 245.0 / 255.0 * cov;
                let sb = 249.0 / 255.0 * cov;
                let inv = 1.0 - cov;
                let dr = data[idx] as f32 / 255.0;
                let dg = data[idx + 1] as f32 / 255.0;
                let db = data[idx + 2] as f32 / 255.0;
                let da = data[idx + 3] as f32 / 255.0;
                data[idx] = ((sr + dr * inv) * 255.0).min(255.0) as u8;
                data[idx + 1] = ((sg + dg * inv) * 255.0).min(255.0) as u8;
                data[idx + 2] = ((sb + db * inv) * 255.0).min(255.0) as u8;
                data[idx + 3] = ((cov + da * inv) * 255.0).min(255.0) as u8;
            }
        }
        pen_x += metrics.advance_width;
    }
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

    let font_bytes = std::fs::read("C:\\Windows\\Fonts\\consola.ttf")
        .expect("failed to load C:\\Windows\\Fonts\\consola.ttf");
    let font = Font::from_bytes(font_bytes, FontSettings::default()).expect("invalid font");
    let mut pixmap = Pixmap::new(W, H).expect("pixmap");
    let pill_path = rounded_rect(0.5, 0.5, W as f32 - 1.0, H as f32 - 1.0, 8.0).unwrap();

    let mut bg_paint = Paint::default();
    bg_paint.set_color(Color::from_rgba8(15, 17, 23, 218));
    bg_paint.anti_alias = true;

    let mut border_paint = Paint::default();
    border_paint.set_color(Color::from_rgba8(255, 255, 255, 32));
    border_paint.anti_alias = true;
    let stroke = Stroke {
        width: 1.0,
        ..Default::default()
    };

    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("FlickBenchTinySkia");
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
            w!("FLICK Bench TinySkia"),
            WS_POPUP,
            32,
            88,
            W as i32,
            H as i32,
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
                biWidth: W as i32,
                biHeight: -(H as i32),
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

        ShowWindow(hwnd, SW_SHOWNA);
        let startup_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let dst_pt = POINT { x: 32, y: 88 };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE {
            cx: W as i32,
            cy: H as i32,
        };
        let dst_slice = std::slice::from_raw_parts_mut(bits as *mut u8, (W * H * 4) as usize);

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

            pixmap.fill(Color::TRANSPARENT);
            pixmap.fill_path(&pill_path, &bg_paint, FillRule::Winding, Transform::identity(), None);
            pixmap.stroke_path(&pill_path, &border_paint, &stroke, Transform::identity(), None);

            let fps = 144 + (frame % 6);
            let cpu = 30 + (frame % 9);
            let gpu = 84 + (frame % 6);
            let temp = 66 + (frame % 5);
            let text = format!(
                "FPS {:>3}  |  1% 112  |  6.9ms  |  CPU {:>2}%  |  GPU {:>2}%  |  {}°C  |  9.2G",
                fps, cpu, gpu, temp
            );
            draw_text(&mut pixmap, &font, &text, 16.0, 27.0, 12.5);

            // Swizzle RGBA -> BGRA for Win32 DIB
            let src = pixmap.data();
            for (d, s) in dst_slice.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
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

        SelectObject(mem_dc, old_bmp);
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
            "renderer=tiny-skia hz={} frames={} startup_ms={:.2} avg_frame_ms={:.3} p95_frame_ms={:.3}",
            hz,
            samples.len(),
            startup_ms,
            avg,
            p95
        );
    }
    Ok(())
}
