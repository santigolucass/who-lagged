//! Per-process dedicated video memory from Windows' "GPU Process Memory" counters.
//! (NVML can't report this under WDDM: nvidia-smi shows [N/A].)
use super::util::wide;
use windows_sys::Win32::System::Performance::*;

pub struct GpuProcessMemory {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    /// 8-byte aligned, as PDH_FMT_COUNTERVALUE_ITEM_W needs.
    buf: Vec<u64>,
}

// Used only from the thread that owns it.
unsafe impl Send for GpuProcessMemory {}

impl GpuProcessMemory {
    /// None on Windows builds without the counter set.
    pub fn open() -> Option<GpuProcessMemory> {
        let mut query: PDH_HQUERY = std::ptr::null_mut();
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 {
            return None;
        }
        let path = wide("\\GPU Process Memory(*)\\Dedicated Usage");
        let mut counter: PDH_HCOUNTER = std::ptr::null_mut();
        if unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) } != 0 {
            unsafe { PdhCloseQuery(query) };
            return None;
        }
        Some(GpuProcessMemory { query, counter, buf: vec![0; 4096] })
    }

    /// (instance name, bytes) for every process using video memory.
    pub fn read(&mut self) -> Vec<(String, f64)> {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return Vec::new();
        }
        let mut st = 0;
        let mut count = 0u32;
        for _ in 0..3 {
            let mut size = (self.buf.len() * 8) as u32;
            st = unsafe {
                PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, self.buf.as_mut_ptr().cast())
            };
            if st != PDH_MORE_DATA {
                break;
            }
            let want = (size as usize).div_ceil(8) + 64;
            if want > 1 << 20 {
                return Vec::new();
            }
            self.buf.resize(want, 0);
        }
        if st != 0 {
            return Vec::new();
        }
        let items =
            unsafe { std::slice::from_raw_parts(self.buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, count as usize) };
        items
            .iter()
            .filter(|it| it.FmtValue.CStatus <= 1 && !it.szName.is_null())
            .map(|it| {
                let name = unsafe {
                    let mut n = 0;
                    while *it.szName.add(n) != 0 {
                        n += 1;
                    }
                    String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, n))
                };
                (name, unsafe { it.FmtValue.Anonymous.doubleValue })
            })
            .collect()
    }
}

impl Drop for GpuProcessMemory {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
