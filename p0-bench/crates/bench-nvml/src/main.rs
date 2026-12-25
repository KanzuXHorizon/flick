use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
use nvml_wrapper::Nvml;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_cpu_times() -> (u64, u64, u64) {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        let _ = GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user));
    }
    (ft_to_u64(idle), ft_to_u64(kernel), ft_to_u64(user))
}

fn read_ram() -> (f64, f64) {
    let mut ms = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut ms);
    }
    let total = ms.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
    let used = (ms.ullTotalPhys - ms.ullAvailPhys) as f64 / (1024.0 * 1024.0 * 1024.0);
    (used, total)
}

fn main() {
    let dur_secs = std::env::args()
        .collect::<Vec<_>>()
        .windows(2)
        .find(|p| p[0] == "--duration")
        .and_then(|p| p[1].parse::<u64>().ok())
        .unwrap_or(10)
        .max(1);

    let t0 = Instant::now();
    let nvml = Nvml::init().expect("NVML init failed");
    let device = nvml.device_by_index(0).expect("NVML device 0 failed");
    let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let name = device.name().unwrap_or_else(|_| "unknown".into());

    let mut prev_cpu = read_cpu_times();
    let mut poll_times = Vec::new();
    let end = Instant::now() + Duration::from_secs(dur_secs);

    while Instant::now() < end {
        let p0 = Instant::now();
        let cur = read_cpu_times();
        let d_idle = cur.0.saturating_sub(prev_cpu.0);
        let d_sys = cur.1.saturating_sub(prev_cpu.1) + cur.2.saturating_sub(prev_cpu.2);
        prev_cpu = cur;
        let cpu_pct = if d_sys > 0 {
            (1.0 - (d_idle as f64 / d_sys as f64)) * 100.0
        } else {
            0.0
        };
        let (ram_used, ram_total) = read_ram();
        let gpu_util = device.utilization_rates().map(|u| u.gpu).ok();
        let gpu_temp = device.temperature(TemperatureSensor::Gpu).ok();
        let gpu_power = device.power_usage().map(|mw| mw as f64 / 1000.0).ok();
        let vram = device
            .memory_info()
            .map(|m| (m.used as f64 / 1048576.0, m.total as f64 / 1048576.0))
            .ok();
        poll_times.push(p0.elapsed().as_secs_f64() * 1000.0);

        println!(
            "cpu={:.1}% ram={:.2}/{:.2}GiB gpu={:?}% temp={:?}C power={:?}W vram={:?}MiB poll_ms={:.3}",
            cpu_pct, ram_used, ram_total, gpu_util, gpu_temp, gpu_power, vram,
            poll_times.last().copied().unwrap_or(0.0)
        );
        std::thread::sleep(Duration::from_secs(1));
    }

    poll_times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = poll_times.iter().sum::<f64>() / poll_times.len().max(1) as f64;
    let p95 = poll_times
        .get(((poll_times.len() as f64) * 0.95) as usize)
        .copied()
        .unwrap_or(avg);
    println!(
        "summary device=\"{}\" init_ms={:.2} polls={} avg_poll_ms={:.3} p95_poll_ms={:.3}",
        name, init_ms, poll_times.len(), avg, p95
    );
}
