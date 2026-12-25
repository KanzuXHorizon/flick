use libloading::{Library, Symbol};
use std::ffi::c_void;
use std::path::PathBuf;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;

#[repr(C)]
struct NvmlUtilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

pub struct NvmlSample {
    pub gpu_pct: Option<f32>,
    pub gpu_temp_c: Option<u32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_clock_mhz: Option<u32>,
    pub vram_used_gb: Option<f32>,
    pub vram_total_gb: Option<f32>,
}

type FnInit = unsafe extern "C" fn() -> i32;
type FnShutdown = unsafe extern "C" fn() -> i32;
type FnGetDev = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type FnGetUtil = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> i32;
type FnGetTemp = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type FnGetPower = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
type FnGetClock = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type FnGetMem = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> i32;

fn trusted_nvml_path() -> Result<PathBuf, String> {
    let mut buf = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if len == 0 || len >= buf.len() {
        return Err("GetSystemDirectoryW failed".into());
    }
    let dir = String::from_utf16_lossy(&buf[..len]);
    Ok(PathBuf::from(dir).join("nvml.dll"))
}

/// Dynamically loaded NVML sensor backend using `GetSystemDirectoryW` trusted path.
pub struct NvmlCollector {
    lib: Library,
    dev: *mut c_void,
    fn_shutdown: FnShutdown,
    fn_util: FnGetUtil,
    fn_temp: FnGetTemp,
    fn_power: FnGetPower,
    fn_clock: FnGetClock,
    fn_mem: FnGetMem,
}

unsafe impl Send for NvmlCollector {}

impl NvmlCollector {
    pub fn try_init() -> Result<Self, String> {
        unsafe {
            let path = trusted_nvml_path()?;
            let lib = Library::new(&path).map_err(|e| format!("load {}: {e}", path.display()))?;
            let fn_init: FnInit = *lib
                .get::<FnInit>(b"nvmlInit_v2\0")
                .map_err(|e| e.to_string())?;
            let fn_shutdown: FnShutdown = *lib
                .get::<FnShutdown>(b"nvmlShutdown\0")
                .map_err(|e| e.to_string())?;
            let fn_get_dev: FnGetDev = *lib
                .get::<FnGetDev>(b"nvmlDeviceGetHandleByIndex_v2\0")
                .map_err(|e| e.to_string())?;
            let fn_util: FnGetUtil = *lib
                .get::<FnGetUtil>(b"nvmlDeviceGetUtilizationRates\0")
                .map_err(|e| e.to_string())?;
            let fn_temp: FnGetTemp = *lib
                .get::<FnGetTemp>(b"nvmlDeviceGetTemperature\0")
                .map_err(|e| e.to_string())?;
            let fn_power: FnGetPower = *lib
                .get::<FnGetPower>(b"nvmlDeviceGetPowerUsage\0")
                .map_err(|e| e.to_string())?;
            let fn_clock: FnGetClock = *lib
                .get::<FnGetClock>(b"nvmlDeviceGetClockInfo\0")
                .map_err(|e| e.to_string())?;
            let fn_mem: FnGetMem = *lib
                .get::<FnGetMem>(b"nvmlDeviceGetMemoryInfo\0")
                .map_err(|e| e.to_string())?;

            let rc = fn_init();
            if rc != 0 {
                return Err(format!("nvmlInit_v2 rc={rc}"));
            }
            let mut dev: *mut c_void = std::ptr::null_mut();
            let rc = fn_get_dev(0, &mut dev);
            if rc != 0 || dev.is_null() {
                let _ = fn_shutdown();
                return Err(format!("nvmlDeviceGetHandleByIndex_v2 rc={rc}"));
            }

            let _keep: Symbol<'_, FnShutdown> = lib.get(b"nvmlShutdown\0").unwrap();
            drop(_keep);

            Ok(Self {
                lib,
                dev,
                fn_shutdown,
                fn_util,
                fn_temp,
                fn_power,
                fn_clock,
                fn_mem,
            })
        }
    }

    pub fn poll(&self) -> NvmlSample {
        unsafe {
            let mut util = NvmlUtilization { gpu: 0, memory: 0 };
            let gpu_pct = if (self.fn_util)(self.dev, &mut util) == 0 {
                Some(util.gpu.min(100) as f32)
            } else {
                None
            };

            let mut temp = 0u32;
            let gpu_temp_c = if (self.fn_temp)(self.dev, 0, &mut temp) == 0 {
                Some(temp)
            } else {
                None
            };

            let mut mw = 0u32;
            let gpu_power_w = if (self.fn_power)(self.dev, &mut mw) == 0 {
                Some(mw as f32 / 1000.0)
            } else {
                None
            };

            let mut mhz = 0u32;
            let gpu_clock_mhz = if (self.fn_clock)(self.dev, 0, &mut mhz) == 0 {
                Some(mhz)
            } else {
                None
            };

            let mut mem = NvmlMemory {
                total: 0,
                free: 0,
                used: 0,
            };
            let (vram_used_gb, vram_total_gb) = if (self.fn_mem)(self.dev, &mut mem) == 0 {
                let gib = 1024.0 * 1024.0 * 1024.0;
                (
                    Some(mem.used as f64 as f32 / gib),
                    Some(mem.total as f64 as f32 / gib),
                )
            } else {
                (None, None)
            };

            NvmlSample {
                gpu_pct,
                gpu_temp_c,
                gpu_power_w,
                gpu_clock_mhz,
                vram_used_gb,
                vram_total_gb,
            }
        }
    }
}

impl Drop for NvmlCollector {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.fn_shutdown)();
            let _ = &self.lib;
        }
    }
}
