use crate::collectors::job::ChildJob;
use crate::metrics::FrameHistory;
use crate::security::{verify_sha256, EXPECTED_PRESENTMON_SHA256};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[derive(Clone, Copy, Debug, Default)]
pub struct FpsSample {
    pub displayed_fps: Option<f32>,
    pub fps_1p_low: Option<f32>,
    pub frametime_ms: Option<f32>,
    pub p99_frametime_ms: Option<f32>,
    pub gpu_latency_ms: Option<f32>,
    pub render_latency_ms: Option<f32>,
    pub display_latency_ms: Option<f32>,
    pub cpu_busy_ms: Option<f32>,
    pub gpu_busy_ms: Option<f32>,
    pub target_pid: Option<u32>,
}

struct SharedFps {
    sample: FpsSample,
    target_name: Option<String>,
    last_frame_at: Option<Instant>,
    exited: bool,
    exit_error: Option<String>,
}

/// Locates upstream open-source Intel PresentMon CLI using trusted application-relative paths only.
/// Never resolves arbitrary binaries from PATH.
pub fn find_presentmon_exe() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p1 = dir.join("PresentMon-2.6.1-x64.exe");
            if p1.is_file() {
                return Some(p1);
            }
            let p2 = dir.join("PresentMon.exe");
            if p2.is_file() {
                return Some(p2);
            }
        }
    }
    None
}

fn foreground_pid() -> Option<u32> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            None
        } else {
            Some(pid)
        }
    }
}

pub fn process_name_for_pid(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 260];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let file = full.rsplit(['\\', '/']).next().unwrap_or(&full);
        let stem = file
            .strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".EXE"))
            .unwrap_or(file);
        if stem.is_empty() {
            None
        } else {
            Some(stem.to_string())
        }
    }
}

fn is_utility_process(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "taskmgr"
            | "explorer"
            | "searchhost"
            | "shellexperiencehost"
            | "startmenuexperiencehost"
            | "applicationframehost"
            | "textinputhost"
            | "flick"
            | "presentmon-2.6.1-x64"
            | "presentmon"
            | "dwm"
            | "antigravity"
            | "code"
            | "devenv"
            | "chrome"
            | "msedge"
            | "firefox"
            | "brave"
            | "opera"
            | "discord"
            | "spotify"
            | "telegram"
            | "zalo"
            | "slack"
            | "obsidian"
            | "notion"
            | "windowsterminal"
            | "pwsh"
            | "powershell"
            | "cmd"
            | "conhost"
            | "notepad"
            | "steam"
            | "steamwebhelper"
            | "epicgameslauncher"
            | "riotclientservices"
            | "riot client"
            | "leagueclient"
            | "leagueclientux"
            | "leagueclientuxrender"
            | "battle.net"
            | "nvidia app"
            | "nvidia overlay"
            | "nvcontainer"
            | "glyph"
    )
}

fn stop_etw_session(name: &str) {
    let mut cmd = Command::new("logman");
    cmd.args(["stop", name, "-ets"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.status();
}

fn clean_app_name(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("<unknown>") || s.eq_ignore_ascii_case("NA") {
        return None;
    }
    let file = s.rsplit(['\\', '/']).next().unwrap_or(s);
    let stem = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .unwrap_or(file);
    let pretty = stem
        .strip_suffix("-Win64-Shipping")
        .or_else(|| stem.strip_suffix("-Win32-Shipping"))
        .unwrap_or(stem);
    if pretty.is_empty() {
        None
    } else {
        Some(pretty.to_string())
    }
}

fn classify_stderr(stderr: &str) -> String {
    let s = stderr.trim();
    let lower = s.to_ascii_lowercase();
    if lower.contains("access is denied")
        || lower.contains("insufficient")
        || lower.contains("performance log users")
        || lower.contains("administrator")
        || lower.contains("error_access_denied")
    {
        "ETW access denied — add user to 'Performance Log Users'".to_string()
    } else if lower.contains("failed to start trace session") {
        "Failed to start ETW session (check permissions or another overlay)".to_string()
    } else if !s.is_empty() {
        let first = s.lines().next().unwrap_or(s);
        let clipped: String = first.chars().take(96).collect();
        format!("PresentMon exited: {clipped}")
    } else {
        "PresentMon exited unexpectedly (likely missing ETW permission)".to_string()
    }
}

/// Headless upstream Intel PresentMon v2.6.1 collector (MIT license, zero injection).
/// - Prefers `MsBetweenPresents` (Render FPS — matches in-game/Steam/RTSS and uncapped above monitor Hz),
///   falling back to `MsBetweenDisplayChange` when unavailable.
/// - Splits windows: 1.0s rolling for responsive live FPS & Frametime, 15.0s rolling for 1% Low / P99.
/// - Locks onto the active game PID so alt-tabbing to Task Manager / Explorer doesn't blank FPS.
/// - Captures bounded stderr so errors (e.g. missing ETW permission) surface cleanly instead of silent `--`.
pub struct PresentMonCollector {
    _job: Option<ChildJob>,
    child: Child,
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedFps>>,
    stderr_buf: Arc<Mutex<String>>,
    reader: Option<JoinHandle<()>>,
    stderr_reader: Option<JoinHandle<()>>,
}

impl PresentMonCollector {
    pub fn try_start() -> Result<Self, String> {
        let pm_path =
            find_presentmon_exe().ok_or("PresentMon binary not found next to flick.exe")?;
        verify_sha256(&pm_path, EXPECTED_PRESENTMON_SHA256)?;
        // Always clean up any stale FlickPresentMon ETW session so events are never starved.
        stop_etw_session("FlickPresentMon");
        let job = ChildJob::new_kill_on_close();
        let mut cmd = Command::new(&pm_path);
        cmd.args([
            "--output_stdout",
            "--no_console_stats",
            "--session_name",
            "FlickPresentMon",
            "--stop_existing_session",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| format!("spawn PresentMon: {e}"))?;
        if let Some(j) = &job {
            let _ = j.assign(&child);
        }
        let stdout = child.stdout.take().ok_or("missing PresentMon stdout")?;
        let stderr = child.stderr.take();

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let shared = Arc::new(Mutex::new(SharedFps {
            sample: FpsSample::default(),
            target_name: None,
            last_frame_at: None,
            exited: false,
            exit_error: None,
        }));
        let shared_bg = Arc::clone(&shared);
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        let stderr_buf_w = Arc::clone(&stderr_buf);

        let stderr_reader = stderr
            .map(|mut se| {
                thread::Builder::new()
                    .name("flick-pm-stderr".into())
                    .spawn(move || {
                        let mut tmp = [0u8; 512];
                        while let Ok(n) = se.read(&mut tmp) {
                            if n == 0 {
                                break;
                            }
                            if let Ok(mut g) = stderr_buf_w.lock() {
                                if g.len() < 2048 {
                                    let text = String::from_utf8_lossy(&tmp[..n]);
                                    let remain = 2048 - g.len();
                                    g.push_str(&text[..text.len().min(remain)]);
                                }
                            }
                        }
                    })
                    .ok()
            })
            .flatten();

        let stderr_buf_r = Arc::clone(&stderr_buf);
        let reader = thread::Builder::new()
            .name("flick-pm-reader".into())
            .spawn(move || {
                let mut rdr = BufReader::with_capacity(16 * 1024, stdout);
                let mut line = String::with_capacity(512);
                let mut col_app: Option<usize> = None;
                let mut col_pid: Option<usize> = None;
                let mut col_pres: Option<usize> = None;
                let mut col_disp: Option<usize> = None;
                let mut col_swap: Option<usize> = None;
                let mut col_gpu_lat: Option<usize> = None;
                let mut col_rnd_lat: Option<usize> = None;
                let mut col_dsp_lat: Option<usize> = None;
                let mut col_cpu_busy: Option<usize> = None;
                let mut col_gpu_busy: Option<usize> = None;

                let mut current_pid: Option<u32> = None;
                let mut current_name: Option<String> = None;
                let mut current_swap: String = String::new();
                let mut locked_game_pid: Option<u32> = None;
                let mut last_locked_frame = Instant::now();

                let mut cached_fg: Option<u32> = None;
                let mut cached_fg_is_util = false;
                let mut last_fg_check = Instant::now() - Duration::from_secs(1);

                // Dual rolling windows: 1.0s responsive live FPS + 15.0s stable 1% Low / P99.
                let mut history_fps = FrameHistory::new(512, 1_000.0);
                let mut history_low = FrameHistory::new(4096, 15_000.0);
                let mut frames_for_pid: u32 = 0;
                let mut scratch = Vec::with_capacity(1024);
                let mut last_pub = Instant::now() - Duration::from_secs(1);

                while !stop_bg.load(Ordering::Relaxed) {
                    line.clear();
                    match rdr.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if col_pid.is_none() {
                        for (i, col) in trimmed.split(',').enumerate() {
                            match col {
                                "Application" => col_app = Some(i),
                                "ProcessID" => col_pid = Some(i),
                                "MsBetweenPresents" => col_pres = Some(i),
                                "MsBetweenDisplayChange" => col_disp = Some(i),
                                "SwapChainAddress" => col_swap = Some(i),
                                "MsGPULatency" => col_gpu_lat = Some(i),
                                "MsRenderPresentLatency" => col_rnd_lat = Some(i),
                                "MsUntilDisplayed" => col_dsp_lat = Some(i),
                                "MsCPUBusy" => col_cpu_busy = Some(i),
                                "MsGPUBusy" => col_gpu_busy = Some(i),
                                _ => {}
                            }
                        }
                        continue;
                    }

                    let (Some(i_pid), Some(i_swap)) = (col_pid, col_swap) else {
                        continue;
                    };
                    if col_pres.is_none() && col_disp.is_none() {
                        continue;
                    }

                    let now = Instant::now();
                    if now.duration_since(last_fg_check) >= Duration::from_millis(250) {
                        last_fg_check = now;
                        let fg = foreground_pid();
                        if fg != cached_fg {
                            cached_fg = fg;
                            cached_fg_is_util = fg
                                .and_then(process_name_for_pid)
                                .map(|n| is_utility_process(&n))
                                .unwrap_or(false);
                        }
                    }

                    let mut row_app = None;
                    let mut row_pid = None;
                    let mut row_pres = None;
                    let mut row_disp = None;
                    let mut row_swap = None;
                    let mut row_gpu_lat = None;
                    let mut row_rnd_lat = None;
                    let mut row_dsp_lat = None;
                    let mut row_cpu_busy = None;
                    let mut row_gpu_busy = None;
                    for (i, field) in trimmed.split(',').enumerate() {
                        if Some(i) == col_app {
                            row_app = Some(field);
                        } else if i == i_pid {
                            row_pid = field.parse::<u32>().ok();
                        } else if Some(i) == col_pres {
                            row_pres = field.parse::<f32>().ok();
                        } else if Some(i) == col_disp {
                            row_disp = field.parse::<f32>().ok();
                        } else if i == i_swap {
                            row_swap = Some(field);
                        } else if Some(i) == col_gpu_lat {
                            row_gpu_lat = field.parse::<f32>().ok();
                        } else if Some(i) == col_rnd_lat {
                            row_rnd_lat = field.parse::<f32>().ok();
                        } else if Some(i) == col_dsp_lat {
                            row_dsp_lat = field.parse::<f32>().ok();
                        } else if Some(i) == col_cpu_busy {
                            row_cpu_busy = field.parse::<f32>().ok();
                        } else if Some(i) == col_gpu_busy {
                            row_gpu_busy = field.parse::<f32>().ok();
                        }
                    }
                    let Some(pid) = row_pid else { continue };

                    // Determine target PID: keep locked game PID when user alt-tabs to Task Manager / Explorer.
                    let target_pid = if cached_fg_is_util
                        && locked_game_pid.is_some()
                        && now.duration_since(last_locked_frame) < Duration::from_secs(5)
                    {
                        locked_game_pid
                    } else {
                        cached_fg
                    };

                    if let Some(target) = target_pid {
                        if pid != target {
                            continue;
                        }
                    }

                    // Prefer MsBetweenPresents (Render FPS, matches in-game & uncapped above monitor Hz);
                    // fall back to MsBetweenDisplayChange if NA.
                    let frame_ms = row_pres
                        .filter(|&v| v > 0.0 && v <= 2000.0)
                        .or_else(|| row_disp.filter(|&v| v > 0.0 && v <= 2000.0));
                    let Some(ft_ms) = frame_ms else {
                        continue;
                    };

                    let swap = row_swap.unwrap_or("");
                    if current_pid != Some(pid)
                        || (!current_swap.is_empty() && current_swap != swap)
                    {
                        let pid_changed = current_pid != Some(pid);
                        current_pid = Some(pid);
                        current_swap.clear();
                        current_swap.push_str(swap);
                        if pid_changed {
                            frames_for_pid = 0;
                            // Prefer PresentMon's CSV Application column (works even on Vanguard/anti-cheat
                            // protected games where OpenProcess returns ACCESS_DENIED!).
                            current_name = row_app
                                .and_then(clean_app_name)
                                .or_else(|| process_name_for_pid(pid));
                            if current_name
                                .as_deref()
                                .map(|n| !is_utility_process(n))
                                .unwrap_or(false)
                            {
                                locked_game_pid = Some(pid);
                            }
                        }
                        history_fps.clear();
                        history_low.clear();
                    }
                    if locked_game_pid == Some(pid) {
                        last_locked_frame = now;
                    }

                    frames_for_pid = frames_for_pid.saturating_add(1);
                    history_fps.push(ft_ms);
                    history_low.push(ft_ms);

                    if now.duration_since(last_pub) >= Duration::from_millis(120) {
                        last_pub = now;
                        if let Some(st_fast) = history_fps.stats(&mut scratch) {
                            let (low1, p99) = history_low
                                .stats(&mut scratch)
                                .map(|s| (s.fps_1p_low, s.p99_frametime_ms))
                                .unwrap_or((None, None));
                            // Trigger almost immediately (~12 sustained frames >= 5 FPS) instead of waiting for 60 frames.
                            let is_real_game = current_name
                                .as_deref()
                                .map(|n| !is_utility_process(n))
                                .unwrap_or(false)
                                && frames_for_pid >= 12
                                && st_fast.fps_avg >= 5.0;
                            if let Ok(mut g) = shared_bg.lock() {
                                g.sample = FpsSample {
                                    displayed_fps: Some(st_fast.fps_avg),
                                    fps_1p_low: low1,
                                    frametime_ms: Some(st_fast.avg_frametime_ms),
                                    p99_frametime_ms: p99,
                                    gpu_latency_ms: row_gpu_lat,
                                    render_latency_ms: row_rnd_lat,
                                    display_latency_ms: row_dsp_lat,
                                    cpu_busy_ms: row_cpu_busy,
                                    gpu_busy_ms: row_gpu_busy,
                                    target_pid: Some(pid),
                                };
                                g.target_name = if is_real_game {
                                    current_name.clone()
                                } else {
                                    None
                                };
                                g.last_frame_at = Some(now);
                            }
                        }
                    }
                }

                if !stop_bg.load(Ordering::Relaxed) {
                    // Give stderr reader a brief moment to flush remaining lines.
                    thread::sleep(Duration::from_millis(60));
                    let se = stderr_buf_r.lock().map(|g| g.clone()).unwrap_or_default();
                    let msg = classify_stderr(&se);
                    if let Ok(mut g) = shared_bg.lock() {
                        g.exited = true;
                        g.exit_error = Some(msg);
                    }
                }
            })
            .map_err(|e| format!("spawn reader thread: {e}"))?;

        Ok(Self {
            _job: job,
            child,
            stop,
            shared,
            stderr_buf,
            reader: Some(reader),
            stderr_reader,
        })
    }

    pub fn poll(&self) -> (FpsSample, Option<String>) {
        if let Ok(g) = self.shared.lock() {
            if let Some(ts) = g.last_frame_at {
                if ts.elapsed() < Duration::from_millis(2200) {
                    return (g.sample, g.target_name.clone());
                }
            }
        }
        (FpsSample::default(), None)
    }

    pub fn last_stderr(&self) -> String {
        self.stderr_buf
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Returns `Some(reason)` if PresentMon exited unexpectedly.
    pub fn health_error(&self) -> Option<String> {
        if let Ok(g) = self.shared.lock() {
            if g.exited {
                return g
                    .exit_error
                    .clone()
                    .or_else(|| Some("PresentMon exited unexpectedly".to_string()));
            }
        }
        None
    }
}

impl Drop for PresentMonCollector {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
        if let Some(h) = self.stderr_reader.take() {
            let _ = h.join();
        }
        // Explicitly stop the kernel ETW trace session so it never leaks or starves future launches.
        stop_etw_session("FlickPresentMon");
    }
}
