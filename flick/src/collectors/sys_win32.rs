use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

pub struct SysWin32Collector {
    prev_idle: Option<u64>,
    prev_total: Option<u64>,
}

impl SysWin32Collector {
    pub fn new() -> Self {
        Self {
            prev_idle: None,
            prev_total: None,
        }
    }

    pub fn read_cpu_pct(&mut self) -> Option<f32> {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        unsafe {
            GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
        }
        let cur_idle = ft_to_u64(idle);
        let cur_total = ft_to_u64(kernel).saturating_add(ft_to_u64(user));

        let result = match (self.prev_idle, self.prev_total) {
            (Some(pi), Some(pt)) => {
                let di = cur_idle.saturating_sub(pi);
                let dt = cur_total.saturating_sub(pt);
                if dt > 0 {
                    Some(((1.0 - (di as f64 / dt as f64)) * 100.0).clamp(0.0, 100.0) as f32)
                } else {
                    None
                }
            }
            _ => None,
        };
        self.prev_idle = Some(cur_idle);
        self.prev_total = Some(cur_total);
        result
    }
}

pub fn read_ram_gb() -> (f32, f32) {
    let mut ms = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        if GlobalMemoryStatusEx(&mut ms).is_err() {
            return (0.0, 0.0);
        }
    }
    let gib = 1024.0 * 1024.0 * 1024.0;
    let total = ms.ullTotalPhys as f64 / gib;
    let used = ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys) as f64 / gib;
    (used as f32, total as f32)
}
