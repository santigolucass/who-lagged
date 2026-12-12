//! NVIDIA GPU telemetry through NVML (nvml.dll is loaded at runtime; absent → None).
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::{Device, Nvml};
use wl_core::model::{GpuSample, GpuSpecs, ThrottleFlags};

pub struct NvmlGpu {
    nvml: &'static Nvml,
    index: u32,
    count: u32,
    last_util_ts: Option<u64>,
}

impl NvmlGpu {
    /// Loads NVML once for the app's lifetime. None without an NVIDIA driver or device.
    pub fn open() -> Option<NvmlGpu> {
        // The driver installs nvml.dll in System32; load it from there by full path.
        let lib = super::util::sys32("nvml.dll");
        let nvml = Nvml::builder().lib_path(lib.as_os_str()).init().ok()?;
        let count = nvml.device_count().ok().filter(|&c| c > 0)?;
        // Device borrows Nvml; the library stays loaded for the whole app run anyway.
        let nvml: &'static Nvml = Box::leak(Box::new(nvml));
        Some(NvmlGpu { nvml, index: 0, count, last_util_ts: None })
    }

    fn device(&self) -> Option<Device<'static>> {
        self.nvml.device_by_index(self.index).ok()
    }

    /// With several GPUs, use the one rendering the game (else the first).
    pub fn select_for(&mut self, game_pid: u32) {
        self.index = (0..self.count)
            .find(|&i| {
                self.nvml
                    .device_by_index(i)
                    .and_then(|d| d.running_graphics_processes())
                    .map(|ps| ps.iter().any(|p| p.pid == game_pid))
                    .unwrap_or(false)
            })
            .unwrap_or(0);
        self.last_util_ts = None;
    }

    pub fn specs(&self) -> Option<GpuSpecs> {
        let d = self.device()?;
        Some(GpuSpecs {
            name: d.name().unwrap_or_else(|_| "NVIDIA GPU".into()),
            vram_total_mb: d.memory_info().map(|m| (m.total / 1_048_576) as u32).unwrap_or(0),
            driver_version: self.nvml.sys_driver_version().unwrap_or_default(),
            // The most this card and slot can do: the current link drops to PCIe 1.0 when idle.
            pcie_gen: d.max_pcie_link_gen().or_else(|_| d.current_pcie_link_gen()).ok().map(|v| v as u8),
            pcie_width: d.max_pcie_link_width().or_else(|_| d.current_pcie_link_width()).ok().map(|v| v as u8),
        })
    }

    /// Pids using any NVIDIA GPU for graphics.
    pub fn graphics_pids(&self) -> Vec<u32> {
        (0..self.count)
            .filter_map(|i| self.nvml.device_by_index(i).ok())
            .filter_map(|d| d.running_graphics_processes().ok())
            .flatten()
            .map(|p| p.pid)
            .collect()
    }

    /// One sample; each failing field becomes 0/None on its own.
    pub fn sample(&mut self, game_pid: u32) -> Option<GpuSample> {
        let d = self.device()?;
        let util = d.utilization_rates().ok();
        let mem = d.memory_info().ok();
        Some(GpuSample {
            util_pct: util.as_ref().map(|u| u.gpu.min(100) as u8).unwrap_or(0),
            mem_util_pct: util.as_ref().map(|u| u.memory.min(100) as u8).unwrap_or(0),
            vram_used_mb: mem.map(|m| (m.used / 1_048_576) as u32).unwrap_or(0),
            temp_c: d.temperature(TemperatureSensor::Gpu).map(|t| t.min(255) as u8).unwrap_or(0),
            core_mhz: d.clock_info(Clock::Graphics).unwrap_or(0),
            mem_mhz: d.clock_info(Clock::Memory).unwrap_or(0),
            power_w: d.power_usage().map(|mw| mw as f32 / 1000.0).unwrap_or(0.0),
            power_limit_w: d.enforced_power_limit().map(|mw| mw as f32 / 1000.0).unwrap_or(0.0),
            fan_pct: d.fan_speed(0).ok().map(|f| f.min(100) as u8),
            throttle: ThrottleFlags(d.current_throttle_reasons().map(|r| r.bits()).unwrap_or(0)),
            game_on_this_gpu: d.running_graphics_processes().ok().map(|ps| ps.iter().any(|p| p.pid == game_pid)),
        })
    }

    /// Per-process 3D-engine use (%), averaged over the samples since the previous call.
    /// Empty if unsupported.
    pub fn process_gpu_pct(&mut self) -> Vec<(u32, f32)> {
        self.process_gpu_pct_checked().unwrap_or_default()
    }

    /// Like `process_gpu_pct`, but None when the driver can't report per-process use
    /// (an empty list then means no process used the GPU).
    pub fn process_gpu_pct_checked(&mut self) -> Option<Vec<(u32, f32)>> {
        let d = self.device()?;
        let samples = match d.process_utilization_stats(self.last_util_ts) {
            Ok(s) => s,
            Err(nvml_wrapper::error::NvmlError::NotFound) => Vec::new(),
            Err(_) => return None,
        };
        // (pid, sum, count)
        let mut acc: Vec<(u32, f32, u32)> = Vec::new();
        for s in &samples {
            self.last_util_ts = Some(self.last_util_ts.map_or(s.timestamp, |t| t.max(s.timestamp)));
            let pct = s.sm_util.min(100) as f32;
            match acc.iter_mut().find(|(p, _, _)| *p == s.pid) {
                Some(e) => {
                    e.1 += pct;
                    e.2 += 1;
                }
                None => acc.push((s.pid, pct, 1)),
            }
        }
        Some(acc.into_iter().map(|(p, sum, n)| (p, sum / n as f32)).collect())
    }
}
