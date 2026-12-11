//! Culprit scoring for one event.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Culprit {
    GpuThermal,
    GpuPowerLimit,
    GpuMaxed,
    VramFull,
    RamFull,
    DiskBottleneck,
    CpuBottleneck,
    CpuThrottling,
    BackgroundApp,
    OnIntegratedGpu,
    DriverOrHardware,
    Unknown,
}

pub const ALL_CULPRITS: [Culprit; 12] = [
    Culprit::GpuThermal,
    Culprit::GpuPowerLimit,
    Culprit::GpuMaxed,
    Culprit::VramFull,
    Culprit::RamFull,
    Culprit::DiskBottleneck,
    Culprit::CpuBottleneck,
    Culprit::CpuThrottling,
    Culprit::BackgroundApp,
    Culprit::OnIntegratedGpu,
    Culprit::DriverOrHardware,
    Culprit::Unknown,
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Evidence {
    GpuTemp { c: u8 },
    ThermalThrottleFlag,
    ClockDrop { from_mhz: u32, to_mhz: u32 },
    PowerAtLimit { w: f32, limit_w: f32 },
    PowerCapFlag,
    GpuUtil { pct: u8 },
    VramUsed { used_mb: u32, total_mb: u32 },
    RamAvail { mb: u32, pct: f32 },
    CommitNearLimit { used_mb: u32, limit_mb: u32 },
    HardFaults { per_s: f32, baseline: f32 },
    DiskActive { pct: f32, hdd: bool },
    DiskQueue { q: f32 },
    CpuMaxCore { pct: f32 },
    CpuTotal { pct: f32 },
    CpuPerf { pct: f32, baseline: f32 },
    BackgroundProc { name: String, cpu_pct: f32, disk_mb_s: f32 },
    DriverReset,
    HardwareError,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CulpritScore {
    pub culprit: Culprit,
    pub score: f32,
    pub evidence: Vec<Evidence>,
}
