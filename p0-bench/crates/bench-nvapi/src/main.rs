use libloading::{Library, Symbol};
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::GetCurrentProcess;

const NVAPI_ID_INITIALIZE: u32 = 0x0150_E828;
const NVAPI_ID_UNLOAD: u32 = 0xD22B_DD7E;
const NVAPI_ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
const NVAPI_ID_GET_THERMAL_SETTINGS: u32 = 0xE364_0A56;

#[repr(C)]
#[derive(Clone, Copy)]
struct NvGpuThermalSensor {
    controller: i32,
    default_min_temp: i32,
    default_max_temp: i32,
    current_temp: i32,
    target: i32,
}

#[repr(C)]
struct NvGpuThermalSettings {
    version: u32,
    count: u32,
    sensor: [NvGpuThermalSensor; 3],
}

fn mem_now() -> (f64, f64) {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc as *mut _ as *mut _, pmc.cb);
        (
            pmc.WorkingSetSize as f64 / 1_048_576.0,
            pmc.PrivateUsage as f64 / 1_048_576.0,
        )
    }
}

fn system_nvapi_path() -> PathBuf {
    let mut buf = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    let dir = String::from_utf16_lossy(&buf[..len]);
    PathBuf::from(dir).join("nvapi64.dll")
}

fn main() {
    let (base_ws, base_priv) = mem_now();
    println!("base ws_mib={base_ws:.2} private_mib={base_priv:.2}");

    let t0 = Instant::now();
    unsafe {
        let path = system_nvapi_path();
        let lib = match Library::new(&path) {
            Ok(l) => l,
            Err(e) => {
                println!("nvapi_load_failed err={e}");
                return;
            }
        };
        let qi: Symbol<unsafe extern "C" fn(u32) -> *mut c_void> =
            match lib.get(b"nvapi_QueryInterface\0") {
                Ok(s) => s,
                Err(e) => {
                    println!("nvapi_qi_missing err={e}");
                    return;
                }
            };

        let init_ptr = qi(NVAPI_ID_INITIALIZE);
        let unload_ptr = qi(NVAPI_ID_UNLOAD);
        let enum_ptr = qi(NVAPI_ID_ENUM_PHYSICAL_GPUS);
        let thermal_ptr = qi(NVAPI_ID_GET_THERMAL_SETTINGS);
        if init_ptr.is_null() || enum_ptr.is_null() || thermal_ptr.is_null() {
            println!("nvapi_fn_missing init={init_ptr:p} enum={enum_ptr:p} thermal={thermal_ptr:p}");
            return;
        }

        let nv_init: unsafe extern "C" fn() -> i32 = std::mem::transmute(init_ptr);
        let nv_unload: Option<unsafe extern "C" fn() -> i32> = if !unload_ptr.is_null() {
            Some(std::mem::transmute(unload_ptr))
        } else {
            None
        };
        let nv_enum: unsafe extern "C" fn(*mut *mut c_void, *mut u32) -> i32 =
            std::mem::transmute(enum_ptr);
        let nv_thermal: unsafe extern "C" fn(*mut c_void, u32, *mut NvGpuThermalSettings) -> i32 =
            std::mem::transmute(thermal_ptr);

        let rc_init = nv_init();
        let mut handles: [*mut c_void; 64] = [std::ptr::null_mut(); 64];
        let mut count = 0u32;
        let rc_enum = nv_enum(handles.as_mut_ptr(), &mut count);
        let init_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let mut settings = NvGpuThermalSettings {
            version: (std::mem::size_of::<NvGpuThermalSettings>() as u32) | (2 << 16),
            count: 0,
            sensor: [NvGpuThermalSensor {
                controller: 0,
                default_min_temp: 0,
                default_max_temp: 0,
                current_temp: 0,
                target: 0,
            }; 3],
        };
        let p0 = Instant::now();
        let rc_th = if count > 0 {
            nv_thermal(handles[0], 0, &mut settings)
        } else {
            -1
        };
        let poll_ms = p0.elapsed().as_secs_f64() * 1000.0;
        let (load_ws, load_priv) = mem_now();

        println!(
            "nvapi rc_init={rc_init} rc_enum={rc_enum} gpus={count} rc_thermal={rc_th} temp_c={} init_ms={init_ms:.2} poll_ms={poll_ms:.3}",
            settings.sensor[0].current_temp
        );
        println!(
            "loaded ws_mib={load_ws:.2} private_mib={load_priv:.2} dWS={:+.2} dPriv={:+.2}",
            load_ws - base_ws,
            load_priv - base_priv
        );

        if let Some(u) = nv_unload {
            let _ = u();
        }
        drop(qi);
        drop(lib);
        std::thread::sleep(Duration::from_millis(250));
        let (un_ws, un_priv) = mem_now();
        println!(
            "unloaded ws_mib={un_ws:.2} private_mib={un_priv:.2} leak_ws={:+.2} leak_priv={:+.2}",
            un_ws - base_ws,
            un_priv - base_priv
        );
    }
}
