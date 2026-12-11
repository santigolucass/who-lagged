//! System counters via PDH (English names, so localized Windows works), plus per-process numbers.
use super::nvml::NvmlGpu;
use super::util::{logical_cores, wide, ProcHandle};
use crate::TelemetrySource;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use wl_core::model::Sample;

struct Counters {
    cpu_total: PDH_HCOUNTER,
    cpu_cores: PDH_HCOUNTER,
    cpu_perf: PDH_HCOUNTER,
    ram_avail: PDH_HCOUNTER,
    committed: PDH_HCOUNTER,
    commit_limit: PDH_HCOUNTER,
    pages_in: PDH_HCOUNTER,
    disk_idle: PDH_HCOUNTER,
    disk_queue: PDH_HCOUNTER,
}

pub struct WinTelemetry {
    query: PDH_HQUERY,
    c: Counters,
    /// 8-byte aligned, as PDH_FMT_COUNTERVALUE_ITEM_W needs.
    core_buf: Vec<u64>,
    game_pid: u32,
    game: Option<ProcHandle>,
    me: Option<ProcHandle>,
    presentmon: Option<ProcHandle>,
    gpu: Option<Arc<Mutex<NvmlGpu>>>,
    cores: u32,
    last_self: Option<(Instant, u64)>,
}

// The PDH handles are only used from the thread that owns WinTelemetry.
unsafe impl Send for WinTelemetry {}

fn add(q: PDH_HQUERY, path: &str) -> PDH_HCOUNTER {
    let mut h: PDH_HCOUNTER = std::ptr::null_mut();
    let w = wide(path);
    if unsafe { PdhAddEnglishCounterW(q, w.as_ptr(), 0, &mut h) } != 0 {
        return std::ptr::null_mut();
    }
    h
}

fn value(h: PDH_HCOUNTER) -> f64 {
    if h.is_null() {
        return 0.0;
    }
    let mut v: PDH_FMT_COUNTERVALUE = Default::default();
    const PDH_FMT_NOCAP100: u32 = 0x0000_8000; // % Processor Performance can exceed 100
    let fmt = PDH_FMT_DOUBLE | PDH_FMT_NOCAP100;
    if unsafe { PdhGetFormattedCounterValue(h, fmt, std::ptr::null_mut(), &mut v) } != 0 || v.CStatus > 1 {
        return 0.0;
    }
    let d = unsafe { v.Anonymous.doubleValue };
    if d.is_finite() { d } else { 0.0 }
}

/// Our own CPU time now. Passed to `WinTelemetry::counting_from` when a session starts, so the
/// first sample's "Who Lagged? CPU" includes the start-up work (ours and PresentMon's).
pub fn own_cpu_mark() -> (Instant, u64) {
    let cpu = ProcHandle::open(unsafe { GetCurrentProcessId() }).map(|h| h.cpu_100ns()).unwrap_or(0);
    (Instant::now(), cpu)
}

impl WinTelemetry {
    /// Measures our CPU use from `mark` (see `own_cpu_mark`) instead of from the first sample.
    pub fn counting_from(mut self, mark: (Instant, u64)) -> Self {
        self.last_self = Some(mark);
        self
    }

    pub fn new(game_pid: u32, game_exe_path: &Path, presentmon_pid: Option<u32>, gpu: Option<Arc<Mutex<NvmlGpu>>>) -> WinTelemetry {
        let mut query: PDH_HQUERY = std::ptr::null_mut();
        unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) };
        let drive = drive_letter(game_exe_path).unwrap_or('C');
        let c = Counters {
            cpu_total: add(query, "\\Processor(_Total)\\% Processor Time"),
            cpu_cores: add(query, "\\Processor(*)\\% Processor Time"),
            cpu_perf: add(query, "\\Processor Information(_Total)\\% Processor Performance"),
            ram_avail: add(query, "\\Memory\\Available MBytes"),
            committed: add(query, "\\Memory\\Committed Bytes"),
            commit_limit: add(query, "\\Memory\\Commit Limit"),
            pages_in: add(query, "\\Memory\\Pages Input/sec"),
            disk_idle: add(query, &format!("\\LogicalDisk({drive}:)\\% Idle Time")),
            disk_queue: add(query, &format!("\\LogicalDisk({drive}:)\\Avg. Disk Queue Length")),
        };
        unsafe { PdhCollectQueryData(query) }; // rate counters need a first reading
        WinTelemetry {
            query,
            c,
            core_buf: Vec::new(),
            game_pid,
            game: ProcHandle::open(game_pid),
            me: ProcHandle::open(unsafe { GetCurrentProcessId() }),
            presentmon: presentmon_pid.and_then(ProcHandle::open),
            gpu,
            cores: logical_cores(),
            last_self: None,
        }
    }

    fn max_core(&mut self) -> f64 {
        let h = self.c.cpu_cores;
        if h.is_null() {
            return 0.0;
        }
        let (mut size, mut count) = ((self.core_buf.len() * 8) as u32, 0u32);
        let mut st = unsafe {
            PdhGetFormattedCounterArrayW(h, PDH_FMT_DOUBLE, &mut size, &mut count, self.core_buf.as_mut_ptr().cast())
        };
        if st == PDH_MORE_DATA {
            self.core_buf.resize((size as usize).div_ceil(8) + 8, 0);
            st = unsafe {
                PdhGetFormattedCounterArrayW(h, PDH_FMT_DOUBLE, &mut size, &mut count, self.core_buf.as_mut_ptr().cast())
            };
        }
        if st != 0 {
            return 0.0;
        }
        let items = unsafe {
            std::slice::from_raw_parts(self.core_buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, count as usize)
        };
        let mut best = 0.0f64;
        for it in items {
            let name = unsafe { widestr(it.szName) };
            if name == "_Total" || it.FmtValue.CStatus > 1 {
                continue;
            }
            let v = unsafe { it.FmtValue.Anonymous.doubleValue };
            if v.is_finite() {
                best = best.max(v);
            }
        }
        best
    }

    fn self_usage(&mut self) -> (f32, f32) {
        let handles = [self.me.as_ref(), self.presentmon.as_ref()];
        let cpu: u64 = handles.iter().flatten().map(|h| h.cpu_100ns()).sum();
        let ws: u64 = handles.iter().flatten().map(|h| h.working_set_bytes()).sum();
        let now = Instant::now();
        let pct = match self.last_self {
            Some((t, c)) => {
                let wall_100ns = now.duration_since(t).as_nanos() as f64 / 100.0;
                if wall_100ns > 0.0 { (cpu.saturating_sub(c) as f64 / (wall_100ns * self.cores as f64) * 100.0) as f32 } else { 0.0 }
            }
            None => 0.0,
        };
        self.last_self = Some((now, cpu));
        (pct, ws as f32 / 1_048_576.0)
    }
}

unsafe fn widestr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

pub fn drive_letter(p: &Path) -> Option<char> {
    let s = p.to_string_lossy();
    let mut ch = s.chars();
    let l = ch.next()?;
    (ch.next() == Some(':') && l.is_ascii_alphabetic()).then(|| l.to_ascii_uppercase())
}

impl TelemetrySource for WinTelemetry {
    fn restart(&mut self, _t_ms: f64) {
        unsafe { PdhCollectQueryData(self.query) };
        self.self_usage();
    }

    fn sample(&mut self, t_ms: f64) -> Sample {
        unsafe { PdhCollectQueryData(self.query) };
        let gpu = self.gpu.as_ref().and_then(|g| g.lock().ok().and_then(|mut g| g.sample(self.game_pid)));
        let (self_cpu_pct, self_working_set_mb) = self.self_usage();
        let mb = 1_048_576.0;
        Sample {
            t_ms,
            gpu,
            cpu_total_pct: value(self.c.cpu_total) as f32,
            cpu_max_core_pct: self.max_core() as f32,
            cpu_perf_pct: value(self.c.cpu_perf) as f32,
            ram_avail_mb: value(self.c.ram_avail) as u32,
            commit_used_mb: (value(self.c.committed) / mb) as u32,
            commit_limit_mb: (value(self.c.commit_limit) / mb) as u32,
            hard_faults_per_s: value(self.c.pages_in) as f32,
            disk_active_pct: (100.0 - value(self.c.disk_idle)).clamp(0.0, 100.0) as f32,
            disk_queue: value(self.c.disk_queue) as f32,
            game_working_set_mb: self.game.as_ref().map(|h| (h.working_set_bytes() / 1_048_576) as u32).unwrap_or(0),
            self_cpu_pct,
            self_working_set_mb,
        }
    }
}

impl Drop for WinTelemetry {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
