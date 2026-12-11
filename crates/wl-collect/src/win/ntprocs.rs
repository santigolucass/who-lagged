//! Process snapshots from one NtQuerySystemInformation call (no process handles opened).
use super::nvml::NvmlGpu;
use super::util::logical_cores;
use crate::procs::{top_procs, ProcCounters};
use crate::ProcessSource;
use std::sync::{Arc, Mutex};
use windows_sys::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows_sys::Win32::Foundation::STATUS_INFO_LENGTH_MISMATCH;
use wl_core::model::ProcSnapshot;

/// Full x64 layout of SYSTEM_PROCESS_INFORMATION (the SDK header hides these fields).
#[repr(C)]
struct SpiEntry {
    next_entry_offset: u32,
    number_of_threads: u32,
    working_set_private_size: i64,
    hard_fault_count: u32,
    number_of_threads_high_watermark: u32,
    cycle_time: u64,
    create_time: i64,
    user_time: i64,
    kernel_time: i64,
    image_name_len: u16,
    image_name_max: u16,
    image_name_buf: *const u16,
    base_priority: i32,
    unique_process_id: usize,
    inherited_from: usize,
    handle_count: u32,
    session_id: u32,
    unique_process_key: usize,
    peak_virtual_size: usize,
    virtual_size: usize,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_page_count: usize,
    read_operation_count: i64,
    write_operation_count: i64,
    other_operation_count: i64,
    read_transfer_count: i64,
    write_transfer_count: i64,
    other_transfer_count: i64,
}

// The layout above must match Windows' x64 SYSTEM_PROCESS_INFORMATION (offsets as in the phnt headers).
#[cfg(target_pointer_width = "64")]
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<SpiEntry>() == 0x100);
    assert!(offset_of!(SpiEntry, user_time) == 0x28);
    assert!(offset_of!(SpiEntry, kernel_time) == 0x30);
    assert!(offset_of!(SpiEntry, image_name_len) == 0x38);
    assert!(offset_of!(SpiEntry, image_name_buf) == 0x40);
    assert!(offset_of!(SpiEntry, unique_process_id) == 0x50);
    assert!(offset_of!(SpiEntry, read_transfer_count) == 0xE8);
    assert!(offset_of!(SpiEntry, write_transfer_count) == 0xF0);
};

pub struct NtProcessSource {
    buf: Vec<u64>,
    prev: Vec<ProcCounters>,
    prev_t: Option<f64>,
    exclude: Vec<u32>,
    cores: u32,
    gpu: Option<Arc<Mutex<NvmlGpu>>>,
    gpu_mem: Option<super::gpumem::GpuProcessMemory>,
}

/// Video-memory holders kept per snapshot.
const VRAM_TOP: usize = 5;

impl NtProcessSource {
    pub fn new(exclude_pids: Vec<u32>, gpu: Option<Arc<Mutex<NvmlGpu>>>) -> Self {
        NtProcessSource { buf: vec![0; 64 * 1024], prev: Vec::new(), prev_t: None, exclude: exclude_pids, cores: logical_cores(), gpu, gpu_mem: super::gpumem::GpuProcessMemory::open() }
    }

    fn read(&mut self) -> Vec<ProcCounters> {
        loop {
            let bytes = (self.buf.len() * 8) as u32;
            let mut needed = 0u32;
            let st = unsafe { NtQuerySystemInformation(SystemProcessInformation, self.buf.as_mut_ptr().cast(), bytes, &mut needed) };
            if st == STATUS_INFO_LENGTH_MISMATCH {
                let want = (needed.max(bytes) as usize + 64 * 1024) / 8;
                if want > 4 * 1024 * 1024 {
                    return Vec::new();
                }
                self.buf.resize(want, 0);
                continue;
            }
            if st < 0 {
                return Vec::new();
            }
            break;
        }
        let mut out = Vec::with_capacity(self.prev.len().max(256));
        let base = self.buf.as_ptr() as *const u8;
        let mut off = 0usize;
        loop {
            let e = unsafe { &*(base.add(off) as *const SpiEntry) };
            let name = if e.image_name_buf.is_null() {
                String::from("System Idle Process")
            } else {
                let s = unsafe { std::slice::from_raw_parts(e.image_name_buf, e.image_name_len as usize / 2) };
                String::from_utf16_lossy(s)
            };
            out.push(ProcCounters {
                pid: e.unique_process_id as u32,
                name,
                cpu_100ns: (e.kernel_time + e.user_time).max(0) as u64,
                io_bytes: (e.read_transfer_count + e.write_transfer_count).max(0) as u64,
            });
            if e.next_entry_offset == 0 {
                break;
            }
            off += e.next_entry_offset as usize;
        }
        out
    }
}

impl ProcessSource for NtProcessSource {
    fn snapshot(&mut self, t_ms: f64) -> ProcSnapshot {
        let cur = self.read();
        let gpu = self.gpu.as_ref().and_then(|g| g.lock().ok().map(|mut g| g.process_gpu_pct())).unwrap_or_default();
        let top = match self.prev_t {
            Some(pt) => top_procs(&self.prev, &cur, &gpu, t_ms - pt, self.cores, &self.exclude),
            None => Vec::new(),
        };
        self.prev = cur;
        self.prev_t = Some(t_ms);
        ProcSnapshot { t_ms, top }
    }

    fn restart(&mut self, t_ms: f64) {
        // NVML reports per-app GPU use since the last call: skip what happened during the pause.
        if let Some(g) = &self.gpu {
            if let Ok(mut g) = g.lock() {
                g.process_gpu_pct();
            }
        }
        self.prev = self.read();
        self.prev_t = Some(t_ms);
    }

    /// Uses the process names from the last `snapshot`.
    fn vram(&mut self, t_ms: f64) -> Option<wl_core::model::VramSnapshot> {
        let inst = self.gpu_mem.as_mut()?.read();
        Some(wl_core::model::VramSnapshot { t_ms, top: crate::procs::vram_top(&inst, &self.prev, VRAM_TOP) })
    }
}
