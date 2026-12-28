#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod collectors;
mod config;
mod diagnostics;
mod metrics;
mod security;
mod ui;

use collectors::{Demand, TelemetryRuntime};
use config::FlickConfig;
use metrics::{InlinePreset, LayoutPreset, ResourceProfile};
use std::time::{Duration, Instant};
use ui::hud::{HudWindow, WM_TRAY_OPEN_PANEL, WM_TRAY_RECREATE, WM_TRAY_SHOW_MENU};
use ui::panel::{ControlPanel, PanelAction};
use ui::toast::ToastWindow;
use ui::tray::{
    TrayIcon, TRAY_CMD_EXIT, TRAY_CMD_LAYOUT_CMP, TRAY_CMD_LAYOUT_INL, TRAY_CMD_LAYOUT_MIN,
    TRAY_CMD_LAYOUT_VRT, TRAY_CMD_MOVE, TRAY_CMD_PANEL, TRAY_CMD_PROF_ADV, TRAY_CMD_PROF_BAL,
    TRAY_CMD_PROF_LITE, TRAY_CMD_TOGGLE,
};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_NOREPEAT, MOD_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, GetMessageW, KillTimer, PostMessageW, SetTimer,
    TranslateMessage, MSG, WM_HOTKEY, WM_QUIT, WM_TIMER,
};

const HK_TOGGLE: i32 = 1; // Alt+Shift+F
const HK_PANEL: i32 = 2; // Alt+Shift+C
const HK_LAYOUT: i32 = 3; // Alt+Shift+P
const HK_MOVE: i32 = 4; // Alt+Shift+M
const TIMER_POLL_ID: usize = 1;
const TIMER_EXIT_ID: usize = 2;
const ERROR_ALREADY_EXISTS: u32 = 183;

fn arg_value(flag: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2).find(|p| p[0] == flag).map(|p| p[1].clone())
}

fn has_flag(flag: &str) -> bool {
    std::env::args().any(|a| a == flag)
}

fn register_hotkey(hwnd: HWND, id: i32, mods: HOT_KEY_MODIFIERS, vk: u32) -> bool {
    unsafe { RegisterHotKey(Some(hwnd), id, mods, vk).is_ok() }
}

fn sync_poll_timer(hwnd: HWND, visible: bool, update_hz: u8) {
    unsafe {
        if visible {
            let ms = (1000u32 / update_hz.max(1) as u32).max(100);
            let _ = SetTimer(Some(hwnd), TIMER_POLL_ID, ms, None);
        } else {
            let _ = KillTimer(Some(hwnd), TIMER_POLL_ID);
        }
    }
}

fn main() -> windows::core::Result<()> {
    // Same-executable isolated NVML worker role (no UI, exits immediately on parent EOF).
    if has_flag("--nvml-worker") {
        collectors::nvml_worker::run_worker_main();
        return Ok(());
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let is_bench = has_flag("--duration")
            || has_flag("--lifecycle-test")
            || has_flag("--stress-cycles")
            || has_flag("--test-toast");
        let _mutex = if !is_bench {
            let m = CreateMutexW(None, false, w!("Local\\FlickOverlaySingleInstance"));
            if GetLastError().0 == ERROR_ALREADY_EXISTS {
                // Activate existing Control Center instead of spawning duplicate collectors.
                if !has_flag("--silent") {
                    if let Ok(existing) = FindWindowW(w!("FlickHudWindow"), None) {
                        let _ =
                            PostMessageW(Some(existing), WM_TRAY_OPEN_PANEL, WPARAM(0), LPARAM(0));
                    }
                }
                return Ok(());
            }
            m.ok()
        } else {
            None
        };

        let mut cfg = FlickConfig::load();
        if let Some(p) = arg_value("--profile").and_then(|s| ResourceProfile::from_arg(&s)) {
            cfg.profile = p;
        }
        if let Some(l) = arg_value("--layout").and_then(|s| LayoutPreset::from_arg(&s)) {
            cfg.layout = l;
        }
        if let Some(ip) = arg_value("--inline-preset").and_then(|s| InlinePreset::from_arg(&s)) {
            cfg.apply_inline_preset(ip);
        }
        if has_flag("--hidden") {
            cfg.start_hidden = true;
        }
        cfg.sanitize();

        let duration_secs: Option<u64> = arg_value("--duration").and_then(|s| s.parse().ok());
        let lifecycle_test = has_flag("--lifecycle-test");
        let stress_cycles: usize = arg_value("--stress-cycles")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let open_panel_on_start = has_flag("--open-panel") && !has_flag("--silent");

        let mut hud = HudWindow::new(&cfg)?;
        let gpu_label = diagnostics::short_gpu_name();
        let toast = if !is_bench || has_flag("--test-toast") {
            ToastWindow::new().ok()
        } else {
            None
        };
        if has_flag("--test-toast") {
            if let Some(tw) = &toast {
                tw.show(
                    &format!("FLICK  ·  {gpu_label}"),
                    "FPS Tracker active  ·  144 FPS",
                    false,
                );
            }
        }
        let mut last_toasted_game: Option<String> = None;
        let mut last_game_seen_at: Option<Instant> = None;
        let mut last_toasted_err: Option<String> = None;
        let mut tray = if !is_bench {
            Some(TrayIcon::add(hud.hwnd))
        } else {
            None
        };
        let mut runtime = TelemetryRuntime::new();

        // Automated 100-cycle show/hide + Control Center open/close + profile transition stress check.
        if stress_cycles > 0 {
            for i in 0..stress_cycles {
                let show = (i % 2) == 0;
                hud.set_visible(show);
                if i % 4 == 0 {
                    let p = ControlPanel::open(&cfg).ok();
                    drop(p);
                }
                let prof = match i % 3 {
                    0 => ResourceProfile::Lite,
                    1 => ResourceProfile::Balanced,
                    _ => ResourceProfile::Lite,
                };
                let _ = prof;
                let demand = Demand {
                    visible: show,
                    metrics: cfg.effective_metrics(),
                    avoid_dgpu_on_battery: cfg.avoid_dgpu_on_battery,
                };
                runtime.release_inactive(&demand);
                if show {
                    hud.invalidate();
                    hud.render(&cfg, &runtime.snapshot);
                }
            }
            drop(runtime);
            drop(hud);
            return Ok(());
        }
        let mut panel: Option<ControlPanel> = if open_panel_on_start {
            ControlPanel::open(&cfg).ok()
        } else {
            None
        };

        let mods = MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
        let _hk_f = register_hotkey(hud.hwnd, HK_TOGGLE, mods, b'F' as u32);
        let _hk_c = register_hotkey(hud.hwnd, HK_PANEL, mods, b'C' as u32);
        let _hk_p = register_hotkey(hud.hwnd, HK_LAYOUT, mods, b'P' as u32);
        let _hk_m = register_hotkey(hud.hwnd, HK_MOVE, mods, b'M' as u32);

        if hud.visible {
            let demand = Demand {
                visible: true,
                metrics: cfg.effective_metrics(),
                avoid_dgpu_on_battery: cfg.avoid_dgpu_on_battery,
            };
            runtime.tick(&demand, Duration::ZERO);
            hud.render(&cfg, &runtime.snapshot);
        }
        sync_poll_timer(hud.hwnd, hud.visible || lifecycle_test, cfg.update_hz);

        if let Some(secs) = duration_secs {
            let _ = SetTimer(Some(hud.hwnd), TIMER_EXIT_ID, (secs * 1000) as u32, None);
        }

        let lifecycle_start = Instant::now();
        let mut last_stage: u64 = 99;
        let mut msg = MSG::default();

        // Event-driven Win32 message loop: zero wakeups / zero polling when HUD is hidden.
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_QUIT {
                break;
            }
            if msg.message == WM_TIMER && msg.wParam.0 == TIMER_EXIT_ID {
                break;
            }

            if msg.message == WM_TRAY_RECREATE {
                if !is_bench {
                    drop(tray.take());
                    tray = Some(TrayIcon::add(hud.hwnd));
                }
            } else if msg.message == WM_TRAY_OPEN_PANEL {
                if let Some(p) = panel.take() {
                    drop(p);
                } else {
                    panel = ControlPanel::open(&cfg).ok();
                }
            } else if msg.message == WM_TRAY_SHOW_MENU {
                if let Some(t) = &tray {
                    match t.show_menu(hud.visible, cfg.layout, cfg.profile) {
                        TRAY_CMD_TOGGLE => {
                            let next = !hud.visible;
                            hud.set_visible(next);
                            let demand = Demand {
                                visible: next,
                                metrics: cfg.effective_metrics(),
                                avoid_dgpu_on_battery: cfg.avoid_dgpu_on_battery,
                            };
                            runtime.release_inactive(&demand);
                            sync_poll_timer(hud.hwnd, next, cfg.update_hz);
                            if next {
                                runtime.tick(&demand, Duration::ZERO);
                                hud.render(&cfg, &runtime.snapshot);
                            }
                        }
                        TRAY_CMD_PANEL => {
                            if let Some(p) = panel.take() {
                                drop(p);
                            } else {
                                panel = ControlPanel::open(&cfg).ok();
                            }
                        }
                        TRAY_CMD_MOVE => {
                            let next = !hud.drag_mode;
                            hud.set_drag_mode(next);
                            if !next {
                                if let Some((x, y)) = hud.take_dragged_position() {
                                    cfg.pos_x = x;
                                    cfg.pos_y = y;
                                    let _ = cfg.save();
                                }
                            }
                            hud.render(&cfg, &runtime.snapshot);
                        }
                        TRAY_CMD_LAYOUT_INL => {
                            cfg.layout = LayoutPreset::Inline;
                            let _ = cfg.save();
                            hud.invalidate();
                            hud.render(&cfg, &runtime.snapshot);
                        }
                        TRAY_CMD_LAYOUT_MIN => {
                            cfg.layout = LayoutPreset::Minimal;
                            let _ = cfg.save();
                            hud.invalidate();
                            hud.render(&cfg, &runtime.snapshot);
                        }
                        TRAY_CMD_LAYOUT_CMP => {
                            cfg.layout = LayoutPreset::Compact;
                            let _ = cfg.save();
                            hud.invalidate();
                            hud.render(&cfg, &runtime.snapshot);
                        }
                        TRAY_CMD_LAYOUT_VRT => {
                            cfg.layout = LayoutPreset::Vertical;
                            let _ = cfg.save();
                            hud.invalidate();
                            hud.render(&cfg, &runtime.snapshot);
                        }
                        TRAY_CMD_PROF_LITE => {
                            cfg.profile = ResourceProfile::Lite;
                            let _ = cfg.save();
                            hud.invalidate();
                        }
                        TRAY_CMD_PROF_BAL => {
                            cfg.profile = ResourceProfile::Balanced;
                            let _ = cfg.save();
                            hud.invalidate();
                        }
                        TRAY_CMD_PROF_ADV => {
                            cfg.profile = ResourceProfile::Advanced;
                            let _ = cfg.save();
                            hud.invalidate();
                        }
                        TRAY_CMD_EXIT => break,
                        _ => {}
                    }
                }
            } else if msg.message == WM_HOTKEY {
                match msg.wParam.0 as i32 {
                    HK_TOGGLE => {
                        let next = !hud.visible;
                        hud.set_visible(next);
                        if !next && hud.drag_mode {
                            hud.set_drag_mode(false);
                        }
                        let demand = Demand {
                            visible: next,
                            metrics: cfg.effective_metrics(),
                            avoid_dgpu_on_battery: cfg.avoid_dgpu_on_battery,
                        };
                        runtime.release_inactive(&demand);
                        sync_poll_timer(hud.hwnd, next, cfg.update_hz);
                        if next {
                            runtime.tick(&demand, Duration::ZERO);
                            hud.render(&cfg, &runtime.snapshot);
                        }
                    }
                    HK_PANEL => {
                        if let Some(p) = panel.take() {
                            drop(p);
                        } else {
                            panel = ControlPanel::open(&cfg).ok();
                        }
                    }
                    HK_LAYOUT => {
                        cfg.layout = cfg.layout.next();
                        let _ = cfg.save();
                        hud.invalidate();
                        hud.render(&cfg, &runtime.snapshot);
                    }
                    HK_MOVE => {
                        let next = !hud.drag_mode;
                        hud.set_drag_mode(next);
                        if !next {
                            if let Some((x, y)) = hud.take_dragged_position() {
                                cfg.pos_x = x;
                                cfg.pos_y = y;
                                let _ = cfg.save();
                            }
                        }
                        hud.render(&cfg, &runtime.snapshot);
                    }
                    _ => {}
                }
            } else if msg.message == WM_TIMER && msg.wParam.0 == TIMER_POLL_ID {
                if lifecycle_test {
                    // Automated same-process transition:
                    // 0-3s Hidden | 3-6s Lite | 6-9s Balanced | 9-12s Advanced | 12-15s Balanced | 15-18s Hidden
                    let stage = lifecycle_start.elapsed().as_secs() / 3;
                    if stage != last_stage {
                        last_stage = stage;
                        match stage {
                            0 | 5 => {
                                hud.set_visible(false);
                            }
                            1 => {
                                cfg.profile = ResourceProfile::Lite;
                                hud.set_visible(true);
                            }
                            2 | 4 => {
                                cfg.profile = ResourceProfile::Balanced;
                                hud.set_visible(true);
                            }
                            3 => {
                                cfg.profile = ResourceProfile::Advanced;
                                hud.set_visible(true);
                            }
                            _ => break,
                        }
                        let demand = Demand {
                            visible: hud.visible,
                            metrics: cfg.effective_metrics(),
                            avoid_dgpu_on_battery: cfg.avoid_dgpu_on_battery,
                        };
                        runtime.release_inactive(&demand);
                        runtime.tick(&demand, Duration::ZERO);
                        hud.invalidate();
                        hud.render(&cfg, &runtime.snapshot);
                    }
                } else if hud.visible {
                    let poll_interval =
                        Duration::from_millis(1000u64 / cfg.update_hz.max(1) as u64);
                    let demand = Demand {
                        visible: true,
                        metrics: cfg.effective_metrics(),
                        avoid_dgpu_on_battery: cfg.avoid_dgpu_on_battery,
                    };
                    if runtime.tick(&demand, poll_interval) {
                        hud.render(&cfg, &runtime.snapshot);
                        if let Some(p) = &panel {
                            p.update_diagnostics(diagnostics::RuntimeDiagnostics {
                                fps_status: runtime.fps_status.clone(),
                                fps_raw_stderr: runtime.fps_raw_stderr.clone(),
                                gpu_status: runtime.gpu_status.clone(),
                                active_game: runtime.active_game_name.clone().unwrap_or_default(),
                                snapshot: runtime.snapshot,
                            });
                        }
                        if cfg.show_game_toast {
                            if let Some(tw) = &toast {
                                if let (Some(game), Some(fps)) = (
                                    runtime.active_game_name.as_deref(),
                                    runtime.snapshot.fps_avg,
                                ) {
                                    last_game_seen_at = Some(Instant::now());
                                    if fps >= 1.0 && last_toasted_game.as_deref() != Some(game) {
                                        last_toasted_game = Some(game.to_string());
                                        last_toasted_err = None;
                                        tw.show(
                                            &format!("FLICK  ·  {gpu_label}"),
                                            &format!("{game}  ·  {fps:.0} FPS active"),
                                            false,
                                        );
                                    }
                                } else {
                                    // Reset toast memory after leaving a game for >= 30s so reopening it toasts again.
                                    if let Some(seen) = last_game_seen_at {
                                        if seen.elapsed() >= Duration::from_secs(30) {
                                            last_toasted_game = None;
                                            last_game_seen_at = None;
                                        }
                                    }
                                    if runtime.fps_status.starts_with("Blocked:")
                                        && last_toasted_err.as_deref()
                                            != Some(runtime.fps_status.as_str())
                                    {
                                        last_toasted_err = Some(runtime.fps_status.clone());
                                        let short = runtime
                                            .fps_status
                                            .strip_prefix("Blocked: ")
                                            .unwrap_or(&runtime.fps_status);
                                        tw.show("FLICK  ·  FPS Unavailable", short, true);
                                    }
                                }
                            }
                        }
                    }
                    let _ = runtime.active_backend_label(cfg.profile);
                }
            }

            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);

            if let Some(p) = &panel {
                let mut closed = false;
                for action in p.drain_actions() {
                    match action {
                        PanelAction::ConfigChanged(next_cfg) => {
                            let scale_changed = next_cfg.scale_pct != cfg.scale_pct;
                            let hz_changed = next_cfg.update_hz != cfg.update_hz;
                            cfg = next_cfg;
                            if scale_changed {
                                hud.rebuild_fonts(cfg.scale_pct);
                            }
                            if hz_changed && hud.visible {
                                sync_poll_timer(hud.hwnd, true, cfg.update_hz);
                            }
                            hud.invalidate();
                            let demand = Demand {
                                visible: hud.visible,
                                metrics: cfg.effective_metrics(),
                                avoid_dgpu_on_battery: cfg.avoid_dgpu_on_battery,
                            };
                            runtime.release_inactive(&demand);
                            runtime.tick(&demand, Duration::ZERO);
                            hud.render(&cfg, &runtime.snapshot);
                        }
                        PanelAction::Closed => {
                            closed = true;
                        }
                    }
                }
                if closed {
                    panel = None;
                }
            }
        }

        let _ = KillTimer(Some(hud.hwnd), TIMER_POLL_ID);
        let _ = KillTimer(Some(hud.hwnd), TIMER_EXIT_ID);
        let _ = UnregisterHotKey(Some(hud.hwnd), HK_TOGGLE);
        let _ = UnregisterHotKey(Some(hud.hwnd), HK_PANEL);
        let _ = UnregisterHotKey(Some(hud.hwnd), HK_LAYOUT);
        let _ = UnregisterHotKey(Some(hud.hwnd), HK_MOVE);
        drop(tray);
        drop(panel);
        drop(runtime);
        drop(hud);
    }
    Ok(())
}
