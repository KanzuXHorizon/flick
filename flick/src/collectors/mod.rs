pub mod fps_presentmon;
pub mod gpu_nvml;
pub mod gpu_pdh;
pub mod job;
pub mod nvml_worker;
pub mod sys_win32;

use crate::metrics::{Freshness, HudSnapshot, MetricId, ResourceProfile};
use std::time::{Duration, Instant};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectorState {
    Idle,
    Active,
    CoolingDown(Instant),
}

pub struct Demand {
    pub visible: bool,
    pub metrics: Vec<MetricId>,
    pub avoid_dgpu_on_battery: bool,
}

impl Demand {
    pub fn wants_cpu(&self) -> bool {
        self.visible && self.metrics.contains(&MetricId::Cpu)
    }

    pub fn wants_ram(&self) -> bool {
        self.visible && self.metrics.contains(&MetricId::Ram)
    }

    pub fn wants_fps(&self) -> bool {
        self.visible
            && self
                .metrics
                .iter()
                .any(|m| matches!(m, MetricId::Fps | MetricId::Fps1pLow | MetricId::Frametime))
    }

    pub fn wants_any_gpu(&self) -> bool {
        self.visible
            && self.metrics.iter().any(|m| {
                matches!(
                    m,
                    MetricId::Gpu
                        | MetricId::Vram
                        | MetricId::GpuTemp
                        | MetricId::GpuPower
                        | MetricId::GpuClock
                )
            })
    }

    pub fn wants_nvml_sensors(&self) -> bool {
        self.visible
            && self.metrics.iter().any(|m| {
                matches!(
                    m,
                    MetricId::GpuTemp | MetricId::GpuPower | MetricId::GpuClock
                )
            })
    }

    pub fn wants_pdh_gpu(&self) -> bool {
        self.visible && self.wants_any_gpu()
    }
}

pub fn is_on_battery() -> bool {
    let mut sps = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut sps).is_ok() {
            return sps.ACLineStatus == 0;
        }
    }
    false
}

pub struct TelemetryRuntime {
    sys: sys_win32::SysWin32Collector,
    pdh: Option<gpu_pdh::PdhGpuCollector>,
    pdh_state: CollectorState,
    nvml_worker: Option<nvml_worker::NvmlWorkerClient>,
    nvml_state: CollectorState,
    fps_pm: Option<fps_presentmon::PresentMonCollector>,
    fps_state: CollectorState,
    pub fps_status: String,
    pub fps_raw_stderr: String,
    pub gpu_status: String,
    pub active_game_name: Option<String>,
    ema_cpu: Option<f32>,
    ema_gpu: Option<f32>,
    last_poll: Option<Instant>,
    pub snapshot: HudSnapshot,
}

impl TelemetryRuntime {
    pub fn new() -> Self {
        Self {
            sys: sys_win32::SysWin32Collector::new(),
            pdh: None,
            pdh_state: CollectorState::Idle,
            nvml_worker: None,
            nvml_state: CollectorState::Idle,
            fps_pm: None,
            fps_state: CollectorState::Idle,
            fps_status: "Idle (not yet started)".to_string(),
            fps_raw_stderr: String::new(),
            gpu_status: "Idle".to_string(),
            active_game_name: None,
            ema_cpu: None,
            ema_gpu: None,
            last_poll: None,
            snapshot: HudSnapshot::default(),
        }
    }

    pub fn release_inactive(&mut self, demand: &Demand) {
        if !demand.wants_nvml_sensors() && self.nvml_worker.is_some() {
            self.nvml_worker = None;
            self.nvml_state = CollectorState::Idle;
        }
        if !demand.wants_pdh_gpu() && self.pdh.is_some() {
            self.pdh = None;
            self.pdh_state = CollectorState::Idle;
        }
        if !demand.wants_fps() && self.fps_pm.is_some() {
            self.fps_pm = None;
            self.fps_state = CollectorState::Idle;
        }
    }

    /// Adaptive poll: does zero work when HUD is hidden, and only initializes the
    /// single lightest backend required by the active ResourceProfile.
    pub fn tick(&mut self, demand: &Demand, min_interval: Duration) -> bool {
        self.release_inactive(demand);
        if !demand.visible {
            self.snapshot.freshness = Freshness::Stale;
            return false;
        }

        let now = Instant::now();
        if let Some(prev) = self.last_poll {
            if now.duration_since(prev) < min_interval {
                return false;
            }
        }
        self.last_poll = Some(now);

        let mut snap = HudSnapshot {
            freshness: Freshness::Fresh,
            updated_at: Some(now),
            ..Default::default()
        };

        if demand.wants_cpu() {
            snap.cpu_pct = smooth_ema(&mut self.ema_cpu, self.sys.read_cpu_pct(), 0.35);
        }
        if demand.wants_ram() {
            let (used, total) = sys_win32::read_ram_gb();
            snap.ram_used_gb = Some(used);
            snap.ram_total_gb = Some(total);
        }

        let on_battery = demand.avoid_dgpu_on_battery && is_on_battery();
        let mut nvml_ok = false;

        if demand.wants_nvml_sensors() && !on_battery {
            if self.nvml_worker.is_none() && can_try(&self.nvml_state, now) {
                match nvml_worker::NvmlWorkerClient::spawn() {
                    Ok(c) => {
                        self.nvml_worker = Some(c);
                        self.nvml_state = CollectorState::Active;
                        self.gpu_status = "NVML worker (AC)".to_string();
                    }
                    Err(e) => {
                        self.gpu_status = format!("PDH fallback (NVML unavailable: {e})");
                        self.nvml_state =
                            CollectorState::CoolingDown(now + Duration::from_secs(15));
                    }
                }
            }
            if let Some(worker) = &mut self.nvml_worker {
                if let Some(sample) = worker.poll() {
                    snap.gpu_pct = sample.gpu_pct;
                    snap.gpu_temp_c = sample.gpu_temp_c;
                    snap.gpu_power_w = sample.gpu_power_w;
                    snap.gpu_clock_mhz = sample.gpu_clock_mhz;
                    snap.vram_used_gb = sample.vram_used_gb;
                    snap.vram_total_gb = sample.vram_total_gb;
                    nvml_ok = true;
                    self.gpu_status = "NVML worker (AC)".to_string();
                } else {
                    // Worker died unexpectedly: drop and fall back cleanly to PDH.
                    self.nvml_worker = None;
                    self.nvml_state = CollectorState::CoolingDown(now + Duration::from_secs(15));
                    self.gpu_status = "PDH fallback (NVML exited)".to_string();
                }
            }
        } else if demand.wants_nvml_sensors() && on_battery {
            // Release NVML worker while on battery so dGPU can sleep.
            if self.nvml_worker.is_some() {
                self.nvml_worker = None;
                self.nvml_state = CollectorState::Idle;
            }
            self.gpu_status = "PDH (Battery guard — Temp paused)".to_string();
        }

        // Always fall back to PDH for GPU% / VRAM when NVML is inactive, failed, or on battery.
        if (!nvml_ok || snap.gpu_pct.is_none()) && demand.wants_pdh_gpu() {
            if self.pdh.is_none() && can_try(&self.pdh_state, now) {
                match gpu_pdh::PdhGpuCollector::try_init() {
                    Ok(c) => {
                        self.pdh = Some(c);
                        self.pdh_state = CollectorState::Active;
                    }
                    Err(e) => {
                        self.gpu_status = format!("PDH unavailable: {e}");
                        self.pdh_state = CollectorState::CoolingDown(now + Duration::from_secs(15));
                    }
                }
            }
            if let Some(pdh) = &mut self.pdh {
                let sample = pdh.poll();
                if snap.gpu_pct.is_none() {
                    snap.gpu_pct = smooth_ema(&mut self.ema_gpu, sample.gpu_pct, 0.35);
                }
                if snap.vram_used_gb.is_none() {
                    snap.vram_used_gb = sample.vram_used_gb;
                }
                if !nvml_ok && !demand.wants_nvml_sensors() {
                    self.gpu_status = "PDH".to_string();
                }
            }
        } else if !demand.wants_any_gpu() {
            self.gpu_status = "Idle".to_string();
        }

        if demand.wants_fps() {
            if self.fps_pm.is_none() && can_try(&self.fps_state, now) {
                match fps_presentmon::PresentMonCollector::try_start() {
                    Ok(c) => {
                        self.fps_pm = Some(c);
                        self.fps_state = CollectorState::Active;
                        self.fps_status = "Active (SHA-256 verified PresentMon v2.6.1)".to_string();
                    }
                    Err(e) => {
                        self.fps_status = format!("Blocked: {e}");
                        self.fps_state = CollectorState::CoolingDown(now + Duration::from_secs(15));
                    }
                }
            }
            if let Some(pm) = &self.fps_pm {
                let raw_se = pm.last_stderr();
                if !raw_se.is_empty() {
                    self.fps_raw_stderr = raw_se;
                }
                if let Some(err) = pm.health_error() {
                    self.fps_status = format!("Blocked: {err}");
                    self.fps_pm = None;
                    self.fps_state = CollectorState::CoolingDown(now + Duration::from_secs(15));
                    self.active_game_name = None;
                } else {
                    let (fs, name) = pm.poll();
                    snap.fps_avg = fs.displayed_fps;
                    snap.fps_1p_low = fs.fps_1p_low;
                    snap.frametime_ms = fs.frametime_ms;
                    snap.p99_frametime_ms = fs.p99_frametime_ms;
                    snap.gpu_latency_ms = fs.gpu_latency_ms;
                    snap.render_latency_ms = fs.render_latency_ms;
                    snap.display_latency_ms = fs.display_latency_ms;
                    snap.cpu_busy_ms = fs.cpu_busy_ms;
                    snap.gpu_busy_ms = fs.gpu_busy_ms;
                    snap.target_pid = fs.target_pid;
                    self.active_game_name = name;
                }
            }
        } else {
            self.active_game_name = None;
        }

        self.snapshot = snap;
        true
    }

    pub fn active_backend_label(&self, profile: ResourceProfile) -> &'static str {
        match profile {
            ResourceProfile::Lite => "Win32",
            ResourceProfile::Balanced if self.pdh.is_some() => "Win32 + PDH",
            ResourceProfile::Advanced if self.nvml_worker.is_some() => "Win32 + NVML Worker",
            _ => "Win32",
        }
    }
}

fn smooth_ema(state: &mut Option<f32>, raw: Option<f32>, alpha: f32) -> Option<f32> {
    let val = raw?;
    let next = match *state {
        Some(prev) => prev + alpha * (val - prev),
        None => val,
    };
    *state = Some(next);
    Some(next)
}

fn can_try(state: &CollectorState, now: Instant) -> bool {
    match state {
        CollectorState::Idle => true,
        CollectorState::Active => true,
        CollectorState::CoolingDown(until) => now >= *until,
    }
}
