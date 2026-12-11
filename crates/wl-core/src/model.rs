//! Session data model. All times are milliseconds since the session started.
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: u16 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionHeader {
    pub format_version: u16,
    pub app_version: String,
    pub game: GameInfo,
    pub started_at_unix_ms: i64,
    /// Player's UTC offset in minutes at session start (e.g. -180 for Brasília).
    pub utc_offset_min: i16,
    pub specs: SystemSpecs,
}

impl SessionHeader {
    /// Session start in the player's local time, as "unix ms" for display.
    pub fn local_start_ms(&self) -> i64 {
        self.started_at_unix_ms + self.utc_offset_min as i64 * 60_000
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameInfo {
    pub exe: String,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemSpecs {
    pub cpu_model: String,
    pub logical_cores: u16,
    pub physical_cores: u16,
    pub ram_total_mb: u32,
    pub ram_speed_mhz: Option<u32>,
    pub gpu: Option<GpuSpecs>,
    pub windows_build: String,
    pub refresh_hz: Option<u32>,
    pub power_plan: Option<String>,
    pub game_drive: DriveKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuSpecs {
    pub name: String,
    pub vram_total_mb: u32,
    pub driver_version: String,
    pub pcie_gen: Option<u8>,
    pub pcie_width: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DriveKind {
    Ssd,
    Hdd,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Record {
    Frame(FrameRec),
    Sample(Sample),
    Procs(ProcSnapshot),
    Marker(Marker),
    /// Added after format version 2 shipped; kept last so older files still read.
    Vram(VramSnapshot),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameRec {
    pub t_ms: f64,
    pub frame_ms: f32,
    pub gpu_busy_ms: Option<f32>,
    pub displayed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub t_ms: f64,
    pub gpu: Option<GpuSample>,
    pub cpu_total_pct: f32,
    pub cpu_max_core_pct: f32,
    pub cpu_perf_pct: f32,
    pub ram_avail_mb: u32,
    pub commit_used_mb: u32,
    pub commit_limit_mb: u32,
    pub hard_faults_per_s: f32,
    pub disk_active_pct: f32,
    pub disk_queue: f32,
    pub game_working_set_mb: u32,
    pub self_cpu_pct: f32,
    pub self_working_set_mb: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuSample {
    pub util_pct: u8,
    pub mem_util_pct: u8,
    pub vram_used_mb: u32,
    pub temp_c: u8,
    pub core_mhz: u32,
    pub mem_mhz: u32,
    pub power_w: f32,
    pub power_limit_w: f32,
    pub fan_pct: Option<u8>,
    pub throttle: ThrottleFlags,
    /// Whether the game process is in NVML's graphics process list for this GPU.
    pub game_on_this_gpu: Option<bool>,
}

/// NVML clocks-event-reason bits, stored verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ThrottleFlags(pub u64);

impl ThrottleFlags {
    pub const SW_POWER_CAP: u64 = 0x4;
    pub const HW_SLOWDOWN: u64 = 0x8;
    pub const SW_THERMAL: u64 = 0x20;
    pub const HW_THERMAL: u64 = 0x40;
    pub const HW_POWER_BRAKE: u64 = 0x80;

    pub fn thermal(&self) -> bool {
        self.0 & (Self::SW_THERMAL | Self::HW_THERMAL | Self::HW_SLOWDOWN) != 0
    }
    pub fn power(&self) -> bool {
        self.0 & (Self::SW_POWER_CAP | Self::HW_POWER_BRAKE) != 0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcSnapshot {
    pub t_ms: f64,
    pub top: Vec<ProcUsage>,
}

/// Which apps held dedicated video memory (largest first), every 5 s.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VramSnapshot {
    pub t_ms: f64,
    pub top: Vec<VramUse>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VramUse {
    pub name: String,
    pub mb: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcUsage {
    pub name: String,
    /// Percent of the whole machine.
    pub cpu_pct: f32,
    pub disk_mb_s: f32,
    /// Share of the NVIDIA GPU's 3D engine (0 when unknown).
    pub gpu_pct: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub t_ms: f64,
    pub kind: MarkerKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MarkerKind {
    Paused,
    Resumed,
    GameExited { exit_code: Option<i32> },
    Crash(CrashKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrashKind {
    GameCrash { exception_code: Option<u32> },
    DriverReset,
    HardwareError,
    PcCrash,
}

pub fn record_time(r: &Record) -> f64 {
    match r {
        Record::Frame(f) => f.t_ms,
        Record::Sample(s) => s.t_ms,
        Record::Procs(p) => p.t_ms,
        Record::Marker(m) => m.t_ms,
        Record::Vram(v) => v.t_ms,
    }
}
