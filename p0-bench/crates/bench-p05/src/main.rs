use libloading::{Library, Symbol};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetSystemTimes};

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

#[derive(Clone, Copy)]
struct MemSnap {
    ws_mib: f64,
    priv_mib: f64,
}

fn mem_now() -> MemSnap {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let _ = GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc as *mut _ as *mut _,
            pmc.cb,
        );
        MemSnap {
            ws_mib: pmc.WorkingSetSize as f64 / (1024.0 * 1024.0),
            priv_mib: pmc.PrivateUsage as f64 / (1024.0 * 1024.0),
        }
    }
}

fn print_mem(tag: &str) -> MemSnap {
    let m = mem_now();
    println!("mem tag={tag} ws_mib={:.2} private_mib={:.2}", m.ws_mib, m.priv_mib);
    m
}

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn bench_win32_baseline(secs: u64) {
    println!("--- WIN32 BASELINE ({secs}s) ---");
    let before = print_mem("win32_before");
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let mut prev_idle = 0u64;
    let mut prev_sys = 0u64;
    let mut poll_ms = Vec::new();

    for i in 0..secs {
        let t0 = Instant::now();
        unsafe {
            let _ = GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user));
            let mut ms = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            let _ = GlobalMemoryStatusEx(&mut ms);
            let cur_idle = ft_to_u64(idle);
            let cur_sys = ft_to_u64(kernel) + ft_to_u64(user);
            if i > 0 {
                let _cpu = 100.0 * (1.0 - (cur_idle - prev_idle) as f64 / (cur_sys - prev_sys).max(1) as f64);
            }
            prev_idle = cur_idle;
            prev_sys = cur_sys;
        }
        poll_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        std::thread::sleep(Duration::from_millis(200));
    }
    let after = print_mem("win32_after");
    let avg = poll_ms.iter().sum::<f64>() / poll_ms.len().max(1) as f64;
    println!(
        "summary backend=win32 delta_ws={:.2} delta_priv={:.2} avg_poll_ms={:.4}",
        after.ws_mib - before.ws_mib,
        after.priv_mib - before.priv_mib,
        avg
    );
}

fn bench_pdh_gpu(secs: u64) {
    println!("--- PDH GPU COUNTERS ({secs}s) ---");
    let before = print_mem("pdh_before");
    let t_init = Instant::now();
    unsafe {
        let mut query = PDH_HQUERY::default();
        let st = PdhOpenQueryW(None, 0, &mut query);
        if st != 0 {
            println!("pdh_open_failed status=0x{st:x}");
            return;
        }
        let mut c_util = PDH_HCOUNTER::default();
        let mut c_vram = PDH_HCOUNTER::default();
        let st_u = PdhAddEnglishCounterW(
            query,
            w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"),
            0,
            &mut c_util,
        );
        let st_m = PdhAddEnglishCounterW(
            query,
            w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
            0,
            &mut c_vram,
        );
        let _ = PdhCollectQueryData(query);
        let init_ms = t_init.elapsed().as_secs_f64() * 1000.0;
        println!("pdh_init_ms={init_ms:.2} add_util=0x{st_u:x} add_vram=0x{st_m:x}");
        let loaded = print_mem("pdh_loaded");

        let mut poll_ms = Vec::new();
        for _ in 0..secs {
            std::thread::sleep(Duration::from_millis(500));
            let t0 = Instant::now();
            let _ = PdhCollectQueryData(query);
            let mut val = PDH_FMT_COUNTERVALUE::default();
            let mut _vtype = 0u32;
            let _ = PdhGetFormattedCounterValue(c_util, PDH_FMT_DOUBLE, Some(&mut _vtype), &mut val);
            let _ = PdhGetFormattedCounterValue(c_vram, PDH_FMT_DOUBLE, Some(&mut _vtype), &mut val);
            poll_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let _ = PdhCloseQuery(query);
        let after_close = print_mem("pdh_after_close");
        let avg = poll_ms.iter().sum::<f64>() / poll_ms.len().max(1) as f64;
        println!(
            "summary backend=pdh delta_ws_loaded={:.2} delta_priv_loaded={:.2} delta_ws_after_close={:.2} delta_priv_after_close={:.2} avg_poll_ms={:.3}",
            loaded.ws_mib - before.ws_mib,
            loaded.priv_mib - before.priv_mib,
            after_close.ws_mib - before.ws_mib,
            after_close.priv_mib - before.priv_mib,
            avg
        );
    }
}

fn bench_nvml_lifecycle(cycles: usize) {
    println!("--- NVML LOAD/UNLOAD LIFECYCLE ({cycles} cycles) ---");
    let base = print_mem("nvml_base");
    for c in 1..=cycles {
        let t_init = Instant::now();
        unsafe {
            let lib = match Library::new("C:\\Windows\\System32\\nvml.dll") {
                Ok(l) => l,
                Err(e) => {
                    println!("nvml load error: {e}");
                    return;
                }
            };
            let init_fn: Symbol<unsafe extern "C" fn() -> i32> = lib.get(b"nvmlInit_v2\0").unwrap();
            let shutdown_fn: Symbol<unsafe extern "C" fn() -> i32> = lib.get(b"nvmlShutdown\0").unwrap();
            let get_dev: Symbol<unsafe extern "C" fn(u32, *mut *mut c_void) -> i32> =
                lib.get(b"nvmlDeviceGetHandleByIndex_v2\0").unwrap();
            let get_util: Symbol<unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> i32> =
                lib.get(b"nvmlDeviceGetUtilizationRates\0").unwrap();
            let get_temp: Symbol<unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32> =
                lib.get(b"nvmlDeviceGetTemperature\0").unwrap();
            let get_pwr: Symbol<unsafe extern "C" fn(*mut c_void, *mut u32) -> i32> =
                lib.get(b"nvmlDeviceGetPowerUsage\0").unwrap();
            let get_mem: Symbol<unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> i32> =
                lib.get(b"nvmlDeviceGetMemoryInfo\0").unwrap();

            let r = init_fn();
            let mut dev: *mut c_void = std::ptr::null_mut();
            let _ = get_dev(0, &mut dev);
            let init_ms = t_init.elapsed().as_secs_f64() * 1000.0;

            let t_poll = Instant::now();
            let mut util = NvmlUtilization { gpu: 0, memory: 0 };
            let mut temp = 0u32;
            let mut pwr = 0u32;
            let mut mem = NvmlMemory { total: 0, free: 0, used: 0 };
            let _ = get_util(dev, &mut util);
            let _ = get_temp(dev, 0, &mut temp);
            let _ = get_pwr(dev, &mut pwr);
            let _ = get_mem(dev, &mut mem);
            let poll_ms = t_poll.elapsed().as_secs_f64() * 1000.0;

            let loaded = mem_now();
            let _ = shutdown_fn();
            drop(init_fn);
            drop(shutdown_fn);
            drop(get_dev);
            drop(get_util);
            drop(get_temp);
            drop(get_pwr);
            drop(get_mem);
            drop(lib);

            std::thread::sleep(Duration::from_millis(250));
            let unloaded = mem_now();
            println!(
                "cycle={c} init_rc={r} init_ms={init_ms:.2} poll_ms={poll_ms:.3} gpu={}% temp={temp}C pwr={:.1}W vram={:.0}MiB | loaded_ws={:.2} loaded_priv={:.2} (dWS={:+.2} dPriv={:+.2}) | unloaded_ws={:.2} unloaded_priv={:.2} (leak_ws={:+.2} leak_priv={:+.2})",
                util.gpu,
                pwr as f64 / 1000.0,
                mem.used as f64 / 1048576.0,
                loaded.ws_mib,
                loaded.priv_mib,
                loaded.ws_mib - base.ws_mib,
                loaded.priv_mib - base.priv_mib,
                unloaded.ws_mib,
                unloaded.priv_mib,
                unloaded.ws_mib - base.ws_mib,
                unloaded.priv_mib - base.priv_mib,
            );
        }
    }
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "all".into());
    match mode.as_str() {
        "win32" => bench_win32_baseline(10),
        "pdh" => bench_pdh_gpu(10),
        "nvml" => bench_nvml_lifecycle(3),
        _ => {
            bench_win32_baseline(5);
            bench_pdh_gpu(6);
            bench_nvml_lifecycle(3);
        }
    }
}
