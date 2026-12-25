use windows::core::w;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};

const PDH_MORE_DATA: u32 = 0x8000_07D2;

pub struct PdhGpuSample {
    pub gpu_pct: Option<f32>,
    pub vram_used_gb: Option<f32>,
}

pub struct PdhGpuCollector {
    query: PDH_HQUERY,
    c_util: PDH_HCOUNTER,
    c_vram: PDH_HCOUNTER,
    buf: Vec<u8>,
    primed: bool,
}

unsafe impl Send for PdhGpuCollector {}

impl PdhGpuCollector {
    pub fn try_init() -> Result<Self, u32> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            let st = PdhOpenQueryW(None, 0, &mut query);
            if st != 0 {
                return Err(st);
            }
            let mut c_util = PDH_HCOUNTER::default();
            let mut c_vram = PDH_HCOUNTER::default();
            let st1 = PdhAddEnglishCounterW(
                query,
                w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"),
                0,
                &mut c_util,
            );
            let st2 = PdhAddEnglishCounterW(
                query,
                w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
                0,
                &mut c_vram,
            );
            if st1 != 0 && st2 != 0 {
                let _ = PdhCloseQuery(query);
                return Err(st1);
            }
            let _ = PdhCollectQueryData(query);
            Ok(Self {
                query,
                c_util,
                c_vram,
                buf: vec![0u8; 32 * 1024],
                primed: false,
            })
        }
    }

    pub fn poll(&mut self) -> PdhGpuSample {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return PdhGpuSample {
                    gpu_pct: None,
                    vram_used_gb: None,
                };
            }
            if !self.primed {
                self.primed = true;
                return PdhGpuSample {
                    gpu_pct: None,
                    vram_used_gb: None,
                };
            }

            // Sum per-process 3D engine usage per LUID bucket so hybrid/multi-GPU doesn't double-count.
            let gpu_pct = self.read_max_luid_util();
            let vram_used_gb = self.read_max_dedicated_vram_gb();
            PdhGpuSample {
                gpu_pct,
                vram_used_gb,
            }
        }
    }

    unsafe fn read_counter_array(&mut self, counter: PDH_HCOUNTER) -> Option<u32> {
        let mut buf_size = self.buf.len() as u32;
        let mut item_count = 0u32;
        let mut st = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buf_size,
            &mut item_count,
            Some(self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W),
        );
        if st == PDH_MORE_DATA {
            let new_len = (buf_size as usize)
                .max(self.buf.len() * 2)
                .min(2 * 1024 * 1024);
            self.buf.resize(new_len, 0);
            buf_size = self.buf.len() as u32;
            st = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                Some(self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W),
            );
        }
        if st == 0 && item_count > 0 {
            Some(item_count)
        } else {
            None
        }
    }

    unsafe fn read_max_luid_util(&mut self) -> Option<f32> {
        let count = self.read_counter_array(self.c_util)? as usize;
        let items = std::slice::from_raw_parts(
            self.buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
            count,
        );
        // Group sums by the `luid_0x...` substring in szName (fixed tiny table, max 8 adapters).
        let mut buckets: [(u64, f64); 8] = [(0, 0.0); 8];
        let mut n_buckets = 0usize;
        for it in items {
            let v = it.FmtValue.Anonymous.doubleValue;
            if !v.is_finite() || v <= 0.0 {
                continue;
            }
            let key = hash_luid(it.szName.0);
            if let Some(pos) = buckets[..n_buckets].iter().position(|(k, _)| *k == key) {
                buckets[pos].1 += v;
            } else if n_buckets < buckets.len() {
                buckets[n_buckets] = (key, v);
                n_buckets += 1;
            }
        }
        if n_buckets == 0 {
            return Some(0.0);
        }
        let max_util = buckets[..n_buckets]
            .iter()
            .map(|(_, s)| *s)
            .fold(0.0f64, f64::max);
        Some(max_util.clamp(0.0, 100.0) as f32)
    }

    unsafe fn read_max_dedicated_vram_gb(&mut self) -> Option<f32> {
        let count = self.read_counter_array(self.c_vram)? as usize;
        let items = std::slice::from_raw_parts(
            self.buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
            count,
        );
        let max_bytes = items
            .iter()
            .map(|it| it.FmtValue.Anonymous.doubleValue)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .fold(0.0f64, f64::max);
        if max_bytes > 0.0 {
            Some((max_bytes / (1024.0 * 1024.0 * 1024.0)) as f32)
        } else {
            None
        }
    }
}

fn hash_luid(ptr: *const u16) -> u64 {
    if ptr.is_null() {
        return 0;
    }
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut idx = 0usize;
    unsafe {
        while idx < 96 {
            let ch = *ptr.add(idx);
            if ch == 0 {
                break;
            }
            // Stop hashing after the `luid_0xXXXXXXXX_0xXXXXXXXX` prefix ends (`_phys`).
            if ch == b'p' as u16 && idx > 16 {
                break;
            }
            hash ^= ch as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
            idx += 1;
        }
    }
    hash
}

impl Drop for PdhGpuCollector {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}
