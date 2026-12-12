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
    BackgroundProc { name: String, cpu_pct: f32, disk_mb_s: f32, gpu_pct: f32 },
    /// An app holding this much dedicated video memory near the event.
    VramHolder { name: String, mb: u32 },
    DriverReset,
    HardwareError,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CulpritScore {
    pub culprit: Culprit,
    pub score: f32,
    pub evidence: Vec<Evidence>,
}

use super::window::{Baseline, TelemetryWindow};
use super::{Event, EventKind};
use crate::model::{CrashKind, DriveKind, MarkerKind, SessionHeader};
use crate::thresholds::Thresholds;

/// Windows' own compositor and session processes draw every frame of every game; they show GPU use
/// A background app reading or writing at least this much while the game drive was busy is
/// taken as the reason it was busy.
const HEAVY_DISK_MB_S: f32 = 100.0;

/// whenever anything runs and are never the "other app" to blame.
pub(crate) fn is_system_gpu_process(name: &str) -> bool {
    ["dwm.exe", "csrss.exe"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

pub(crate) fn is_own_process(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("who-lagged") || n.starts_with("presentmon")
}

fn fmax(it: impl Iterator<Item = f32>) -> Option<f32> {
    it.fold(None, |m, v| Some(m.map_or(v, |m: f32| m.max(v))))
}
fn fmin(it: impl Iterator<Item = f32>) -> Option<f32> {
    it.fold(None, |m, v| Some(m.map_or(v, |m: f32| m.min(v))))
}

/// Scores every culprit for one event. Returns only scores > 0, highest first.
pub fn score_event(ev: &Event, w: &TelemetryWindow, base: &Baseline, header: &SessionHeader, th: &Thresholds) -> Vec<CulpritScore> {
    let specs = &header.specs;
    let mut out: Vec<CulpritScore> = Vec::new();
    let mut disk_app = false;
    let mut push = |culprit, score: f32, evidence| {
        if score > 0.0 {
            out.push(CulpritScore { culprit, score, evidence });
        }
    };
    let gpus: Vec<_> = w.samples.iter().filter_map(|s| s.gpu.as_ref()).collect();

    // GPU rules.
    if !gpus.is_empty() {
        let max_temp = gpus.iter().map(|g| g.temp_c).max().unwrap_or(0);
        let min_clock = gpus.iter().map(|g| g.core_mhz).min().unwrap_or(0);
        let thermal_flag = gpus.iter().any(|g| g.throttle.thermal());
        let power_flag = gpus.iter().any(|g| g.throttle.power());
        let clock_dropped = base.gpu_core_mhz > 0.0 && (min_clock as f32) <= base.gpu_core_mhz * 0.9;

        let mut ev_t = vec![Evidence::GpuTemp { c: max_temp }];
        if thermal_flag {
            ev_t.push(Evidence::ThermalThrottleFlag);
        }
        if clock_dropped {
            ev_t.push(Evidence::ClockDrop { from_mhz: base.gpu_core_mhz as u32, to_mhz: min_clock });
        }
        let s = if thermal_flag { 0.9 } else if max_temp >= 83 && clock_dropped { 0.5 } else { 0.0 };
        push(Culprit::GpuThermal, s, ev_t);

        let peak = gpus
            .iter()
            .filter(|g| g.power_limit_w > 0.0)
            .map(|g| (g.power_w, g.power_limit_w))
            .fold(None, |m: Option<(f32, f32)>, v| match m {
                Some(m) if m.0 / m.1 >= v.0 / v.1 => Some(m),
                _ => Some(v),
            });
        if let Some((pw, lim)) = peak {
            let ratio = pw / lim;
            let s = if power_flag && ratio >= 0.95 { 0.8 } else if ratio >= 0.98 { 0.5 } else { 0.0 };
            let mut e = vec![Evidence::PowerAtLimit { w: pw, limit_w: lim }];
            if power_flag {
                e.push(Evidence::PowerCapFlag);
            }
            push(Culprit::GpuPowerLimit, s, e);
        }

        if matches!(ev.kind, EventKind::LowFps) && !thermal_flag && !power_flag {
            let mean = gpus.iter().map(|g| g.util_pct as f32).sum::<f32>() / gpus.len() as f32;
            if mean >= 95.0 {
                push(Culprit::GpuMaxed, 0.7, vec![Evidence::GpuUtil { pct: mean.round() as u8 }]);
            }
        }

        if let Some(total) = specs.gpu.as_ref().map(|g| g.vram_total_mb).filter(|t| *t > 0) {
            let used: Vec<u32> = gpus.iter().map(|g| g.vram_used_mb).collect();
            let peak = *used.iter().max().unwrap();
            if peak as f32 >= total as f32 * 0.95 {
                let rising = used.last() > used.first();
                let mut e = vec![Evidence::VramUsed { used_mb: peak, total_mb: total }];
                // Who held it: the two largest holders in the nearest snapshot.
                if let Some(v) = w.vram.iter().min_by(|a, b| {
                    (a.t_ms - ev.start_ms).abs().total_cmp(&(b.t_ms - ev.start_ms).abs())
                }) {
                    let mut top: Vec<_> =
                        v.top.iter().filter(|u| u.mb >= 256 && !is_system_gpu_process(&u.name)).collect();
                    top.sort_by_key(|u| std::cmp::Reverse(u.mb));
                    e.extend(top.into_iter().take(2).map(|u| Evidence::VramHolder { name: u.name.clone(), mb: u.mb }));
                }
                push(Culprit::VramFull, if rising { 0.8 } else { 0.6 }, e);
            }
        }
    }

    // Memory.
    if !w.samples.is_empty() {
        let min_avail = w.samples.iter().map(|s| s.ram_avail_mb).min().unwrap();
        let low_ram = specs.ram_total_mb > 0 && (min_avail as f32) < specs.ram_total_mb as f32 * 0.10;
        let commit = w
            .samples
            .iter()
            .filter(|s| s.commit_limit_mb > 0)
            .find(|s| s.commit_used_mb as f32 >= s.commit_limit_mb as f32 * 0.95);
        let faults = fmax(w.samples.iter().map(|s| s.hard_faults_per_s)).unwrap_or(0.0);
        let swapping = faults >= (3.0 * base.hard_faults).max(50.0);
        let mut e = Vec::new();
        if low_ram {
            let pct = min_avail as f32 / specs.ram_total_mb as f32 * 100.0;
            e.push(Evidence::RamAvail { mb: min_avail, pct });
        }
        if let Some(c) = commit {
            e.push(Evidence::CommitNearLimit { used_mb: c.commit_used_mb, limit_mb: c.commit_limit_mb });
        }
        if swapping {
            e.push(Evidence::HardFaults { per_s: faults, baseline: base.hard_faults });
        }
        let pressure = low_ram || commit.is_some();
        // Hard faults alone are not "RAM full": with plenty free they are files being read
        // through memory (an updater, the game streaming), not Windows running out.
        let s = match (pressure, swapping) {
            (true, true) => 0.85,
            (true, false) => 0.5,
            _ => 0.0,
        };
        push(Culprit::RamFull, s, e);

        // Disk.
        let active = fmax(w.samples.iter().map(|s| s.disk_active_pct)).unwrap_or(0.0);
        let queue = fmax(w.samples.iter().map(|s| s.disk_queue)).unwrap_or(0.0);
        if active >= 90.0 || queue >= 2.0 {
            let hdd = specs.game_drive == DriveKind::Hdd;
            let mut e = vec![Evidence::DiskActive { pct: active, hdd }];
            if queue >= 2.0 {
                e.push(Evidence::DiskQueue { q: queue });
            }
            let disk_score = if hdd { 0.85 } else { 0.75 };
            // Another app moving this much data is what kept the drive busy: name it.
            let game = header.game.exe.to_ascii_lowercase();
            let writer = w
                .procs
                .iter()
                .copied()
                .chain(w.procs_before)
                .flat_map(|p| p.top.iter())
                .filter(|u| u.name.to_ascii_lowercase() != game && !is_own_process(&u.name))
                .filter(|u| u.disk_mb_s.is_finite() && u.disk_mb_s >= HEAVY_DISK_MB_S)
                .max_by(|a, b| a.disk_mb_s.total_cmp(&b.disk_mb_s));
            if let Some(u) = writer {
                disk_app = true;
                let mut ev = vec![Evidence::BackgroundProc {
                    name: u.name.clone(),
                    cpu_pct: u.cpu_pct,
                    disk_mb_s: u.disk_mb_s,
                    gpu_pct: u.gpu_pct,
                }];
                ev.extend(e.iter().cloned());
                push(Culprit::BackgroundApp, disk_score + 0.05, ev);
            }
            push(Culprit::DiskBottleneck, disk_score, e);
        }

        // CPU.
        let max_core = fmax(w.samples.iter().map(|s| s.cpu_max_core_pct)).unwrap_or(0.0);
        let cpu_total = fmax(w.samples.iter().map(|s| s.cpu_total_pct)).unwrap_or(0.0);
        if max_core >= 95.0 || cpu_total >= 90.0 {
            let mut e = vec![Evidence::CpuMaxCore { pct: max_core }, Evidence::CpuTotal { pct: cpu_total }];
            let s = if gpus.is_empty() {
                0.5
            } else {
                let util = fmin(gpus.iter().map(|g| g.util_pct as f32)).unwrap_or(100.0);
                e.push(Evidence::GpuUtil { pct: util as u8 });
                if util < 85.0 { 0.75 } else { 0.0 }
            };
            push(Culprit::CpuBottleneck, s, e);
        }
        if base.cpu_perf > 0.0 {
            let loaded_min = fmin(w.samples.iter().filter(|s| s.cpu_total_pct >= 50.0).map(|s| s.cpu_perf_pct));
            if let Some(p) = loaded_min.filter(|p| *p <= base.cpu_perf * 0.8) {
                push(Culprit::CpuThrottling, 0.7, vec![Evidence::CpuPerf { pct: p, baseline: base.cpu_perf }]);
            }
        }
    }

    // Background apps.
    let game = header.game.exe.to_ascii_lowercase();
    let before = |name: &str| {
        w.procs_before
            .and_then(|p| p.top.iter().find(|u| u.name.eq_ignore_ascii_case(name)))
            .map(|u| (u.cpu_pct, u.disk_mb_s, u.gpu_pct))
            .unwrap_or((0.0, 0.0, 0.0))
    };
    let mut best: Option<(f32, &crate::model::ProcUsage)> = None;
    for snap in &w.procs {
        for u in &snap.top {
            if u.name.to_ascii_lowercase() == game || is_own_process(&u.name) {
                continue;
            }
            let (bc, bd, bg) = before(&u.name);
            let cpu_spike = u.cpu_pct >= 15.0 && u.cpu_pct >= 2.0 * bc && u.cpu_pct > bc;
            let disk_spike = u.disk_mb_s >= 50.0 && u.disk_mb_s >= 2.0 * bd && u.disk_mb_s > bd;
            let gpu_spike =
                !is_system_gpu_process(&u.name) && u.gpu_pct >= 20.0 && u.gpu_pct >= 2.0 * bg && u.gpu_pct > bg;
            if cpu_spike || disk_spike || gpu_spike {
                let weight = u.cpu_pct + u.disk_mb_s / 5.0 + u.gpu_pct;
                if best.is_none_or(|(bw, _)| weight > bw) {
                    best = Some((weight, u));
                }
            }
        }
    }
    if let Some((_, u)) = best.filter(|_| !disk_app) {
        push(
            Culprit::BackgroundApp,
            0.7,
            vec![Evidence::BackgroundProc { name: u.name.clone(), cpu_pct: u.cpu_pct, disk_mb_s: u.disk_mb_s, gpu_pct: u.gpu_pct }],
        );
    }

    // Driver reset / hardware error.
    let mut e = Vec::new();
    for m in &w.markers {
        match m.kind {
            MarkerKind::Crash(CrashKind::DriverReset) => e.push(Evidence::DriverReset),
            MarkerKind::Crash(CrashKind::HardwareError) => e.push(Evidence::HardwareError),
            _ => {}
        }
    }
    if !e.is_empty() {
        push(Culprit::DriverOrHardware, 0.95, e);
    }

    // A condition that held for most of the session is how this PC normally runs,
    // so it is weaker evidence for any single hitch.
    for c in &mut out {
        let common = match c.culprit {
            Culprit::GpuThermal => base.thermal_frac,
            Culprit::GpuPowerLimit => base.power_frac,
            Culprit::VramFull => base.vram_full_frac,
            Culprit::RamFull => base.ram_low_frac,
            Culprit::DiskBottleneck => base.disk_busy_frac,
            Culprit::CpuBottleneck => base.cpu_busy_frac,
            _ => 0.0,
        };
        if common >= th.common_condition_frac {
            c.score *= th.common_condition_factor;
        }
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}
