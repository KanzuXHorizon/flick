use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, PostQuitMessage,
    RegisterClassW, ShowWindow, TranslateMessage, UpdateLayeredWindow, MSG, PM_REMOVE, SW_SHOWNA,
    ULW_ALPHA, WM_DESTROY, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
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
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("FlickBenchD2D");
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
            w!("FLICK Bench D2D"),
            WS_POPUP,
            32,
            144,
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
                biHeight: -H,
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

        let d2d_factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let rt: ID2D1DCRenderTarget = d2d_factory.CreateDCRenderTarget(&rt_props)?;
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let fmt = dwrite.CreateTextFormat(
            w!("Consolas"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.5,
            w!("en-us"),
        )?;
        fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;

        let bg_brush = rt.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 15.0 / 255.0,
                g: 17.0 / 255.0,
                b: 23.0 / 255.0,
                a: 0.86,
            },
            None,
        )?;
        let border_brush = rt.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.12,
            },
            None,
        )?;
        let text_brush = rt.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 241.0 / 255.0,
                g: 245.0 / 255.0,
                b: 249.0 / 255.0,
                a: 1.0,
            },
            None,
        )?;

        let pill = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 0.5,
                top: 0.5,
                right: W as f32 - 0.5,
                bottom: H as f32 - 0.5,
            },
            radiusX: 8.0,
            radiusY: 8.0,
        };
        let text_rect = D2D_RECT_F {
            left: 8.0,
            top: 0.0,
            right: W as f32 - 8.0,
            bottom: H as f32,
        };
        let bind_rect = RECT {
            left: 0,
            top: 0,
            right: W,
            bottom: H,
        };

        ShowWindow(hwnd, SW_SHOWNA);
        let startup_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let dst_pt = POINT { x: 32, y: 144 };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE { cx: W, cy: H };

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

            let fps = 144 + (frame % 6);
            let cpu = 30 + (frame % 9);
            let gpu = 84 + (frame % 6);
            let temp = 66 + (frame % 5);
            let text = format!(
                "FPS {:>3}  |  1% 112  |  6.9ms  |  CPU {:>2}%  |  GPU {:>2}%  |  {}°C  |  9.2G",
                fps, cpu, gpu, temp
            );
            let wide: Vec<u16> = text.encode_utf16().collect();

            rt.BindDC(mem_dc, &bind_rect)?;
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            rt.FillRoundedRectangle(&pill, &bg_brush);
            rt.DrawRoundedRectangle(&pill, &border_brush, 1.0, None);
            rt.DrawText(
                &wide,
                &fmt,
                &text_rect,
                &text_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
            rt.EndDraw(None, None)?;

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
            "renderer=d2d_sw hz={} frames={} startup_ms={:.2} avg_frame_ms={:.3} p95_frame_ms={:.3}",
            hz,
            samples.len(),
            startup_ms,
            avg,
            p95
        );
    }
    Ok(())
}
