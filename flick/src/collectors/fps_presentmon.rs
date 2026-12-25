use crate::collectors::job::ChildJob;
use crate::metrics::FrameHistory;
use crate::security::{verify_sha256, EXPECTED_PRESENTMON_SHA256};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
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
    last_frame_at: Option<Instant>,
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

/// Headless upstream Intel PresentMon v2.6.1 collector (MIT license, zero injection).
/// Parses `MsBetweenDisplayChange` for Displayed FPS (skips dropped/NA frames),
/// isolates to the active foreground PID, feeds bounded 30s `FrameHistory`.
pub struct PresentMonCollector {
    _job: Option<ChildJob>,
    child: Child,
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedFps>>,
    reader: Option<JoinHandle<()>>,
}

impl PresentMonCollector {
    pub fn try_start() -> Result<Self, String> {
        let pm_path =
            find_presentmon_exe().ok_or("PresentMon binary not found next to flick.exe")?;
        verify_sha256(&pm_path, EXPECTED_PRESENTMON_SHA256)?;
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
        .stderr(Stdio::null());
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

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let shared = Arc::new(Mutex::new(SharedFps {
            sample: FpsSample::default(),
            last_frame_at: None,
        }));
        let shared_bg = Arc::clone(&shared);

        let reader = thread::Builder::new()
            .name("flick-pm-reader".into())
            .spawn(move || {
                let mut rdr = BufReader::with_capacity(16 * 1024, stdout);
                let mut line = String::with_capacity(512);
                let mut col_pid: Option<usize> = None;
                let mut col_disp: Option<usize> = None;
                let mut col_swap: Option<usize> = None;
                let mut col_gpu_lat: Option<usize> = None;
                let mut col_rnd_lat: Option<usize> = None;
                let mut col_dsp_lat: Option<usize> = None;
                let mut col_cpu_busy: Option<usize> = None;
                let mut col_gpu_busy: Option<usize> = None;
                let mut current_pid: Option<u32> = None;
                let mut current_swap: String = String::new();
                let mut history = FrameHistory::new(4096, 30_000.0);
                let mut scratch = Vec::with_capacity(1024);
                let mut frames_since_pub = 0u32;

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
                                "ProcessID" => col_pid = Some(i),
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

                    let (Some(i_pid), Some(i_disp), Some(i_swap)) = (col_pid, col_disp, col_swap)
                    else {
                        continue;
                    };

                    // Track active foreground PID; ignore FLICK's own overlay PID.
                    let fg = foreground_pid();
                    let mut row_pid = None;
                    let mut row_disp = None;
                    let mut row_swap = None;
                    let mut row_gpu_lat = None;
                    let mut row_rnd_lat = None;
                    let mut row_dsp_lat = None;
                    let mut row_cpu_busy = None;
                    let mut row_gpu_busy = None;
                    for (i, field) in trimmed.split(',').enumerate() {
                        if i == i_pid {
                            row_pid = field.parse::<u32>().ok();
                        } else if i == i_disp {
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
                    if let Some(target) = fg {
                        if pid != target {
                            continue;
                        }
                    }
                    let Some(disp_ms) = row_disp else {
                        // Dropped or NA frame: exclude from Displayed FPS.
                        continue;
                    };
                    if disp_ms <= 0.0 || disp_ms > 2000.0 {
                        continue;
                    }

                    let swap = row_swap.unwrap_or("");
                    if current_pid != Some(pid)
                        || (!current_swap.is_empty() && current_swap != swap)
                    {
                        current_pid = Some(pid);
                        current_swap.clear();
                        current_swap.push_str(swap);
                        history.clear();
                        frames_since_pub = 0;
                    }

                    history.push(disp_ms);
                    frames_since_pub += 1;

                    if frames_since_pub >= 4 {
                        frames_since_pub = 0;
                        if let Some(st) = history.stats(&mut scratch) {
                            if let Ok(mut g) = shared_bg.lock() {
                                g.sample = FpsSample {
                                    displayed_fps: Some(st.fps_avg),
                                    fps_1p_low: st.fps_1p_low,
                                    frametime_ms: Some(st.avg_frametime_ms),
                                    p99_frametime_ms: st.p99_frametime_ms,
                                    gpu_latency_ms: row_gpu_lat,
                                    render_latency_ms: row_rnd_lat,
                                    display_latency_ms: row_dsp_lat,
                                    cpu_busy_ms: row_cpu_busy,
                                    gpu_busy_ms: row_gpu_busy,
                                    target_pid: Some(pid),
                                };
                                g.last_frame_at = Some(Instant::now());
                            }
                        }
                    }
                }
            })
            .map_err(|e| format!("spawn reader thread: {e}"))?;

        Ok(Self {
            _job: job,
            child,
            stop,
            shared,
            reader: Some(reader),
        })
    }

    pub fn poll(&self) -> FpsSample {
        if let Ok(g) = self.shared.lock() {
            if let Some(ts) = g.last_frame_at {
                if ts.elapsed() < Duration::from_millis(1800) {
                    return g.sample;
                }
            }
        }
        FpsSample::default()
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
    }
}
