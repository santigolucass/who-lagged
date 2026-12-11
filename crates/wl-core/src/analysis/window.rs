//! Telemetry around an event, and the session's normal state to compare against.
use super::frames::Ranges;
use super::Event;
use crate::format::Session;
use crate::model::{Marker, ProcSnapshot, Record, Sample, VramSnapshot};
use crate::thresholds::Thresholds;
use serde::{Deserialize, Serialize};

pub use super::rules::score_event;

/// Medians over active, post-warm-up samples. Always finite (0 when absent).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Baseline {
    pub gpu_util: f32,
    pub gpu_temp: f32,
    pub gpu_core_mhz: f32,
    pub cpu_perf: f32,
    pub hard_faults: f32,
    pub cpu_total: f32,
    /// Share of normal samples (0–1) in which each culprit's condition already held.
    pub thermal_frac: f32,
    pub power_frac: f32,
    pub vram_full_frac: f32,
    pub ram_low_frac: f32,
    pub disk_busy_frac: f32,
    pub cpu_busy_frac: f32,
}

fn med(mut v: Vec<f32>) -> f32 {
    v.retain(|x| x.is_finite());
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn frac<T>(v: &[T], f: impl Fn(&T) -> bool) -> f32 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().filter(|x| f(x)).count() as f32 / v.len() as f32
    }
}

pub fn baseline(s: &Session, r: &Ranges) -> Baseline {
    let samples: Vec<&Sample> = s
        .records
        .iter()
        .filter_map(|x| match x {
            Record::Sample(smp) if r.analysis.iter().any(|(a, b)| smp.t_ms >= *a && smp.t_ms < *b) => Some(smp),
            _ => None,
        })
        .collect();
    let gpus: Vec<_> = samples.iter().filter_map(|s| s.gpu.as_ref()).collect();
    let specs = &s.header.specs;
    let vram_total = specs.gpu.as_ref().map(|g| g.vram_total_mb).unwrap_or(0) as f32;
    let ram_total = specs.ram_total_mb as f32;
    Baseline {
        thermal_frac: frac(&gpus, |g| g.throttle.thermal()),
        power_frac: frac(&gpus, |g| g.throttle.power() || (g.power_limit_w > 0.0 && g.power_w >= g.power_limit_w * 0.98)),
        vram_full_frac: frac(&gpus, |g| vram_total > 0.0 && g.vram_used_mb as f32 >= vram_total * 0.95),
        ram_low_frac: frac(&samples, |x| {
            (ram_total > 0.0 && (x.ram_avail_mb as f32) < ram_total * 0.10)
                || (x.commit_limit_mb > 0 && x.commit_used_mb as f32 >= x.commit_limit_mb as f32 * 0.95)
        }),
        disk_busy_frac: frac(&samples, |x| x.disk_active_pct >= 90.0 || x.disk_queue >= 2.0),
        cpu_busy_frac: frac(&samples, |x| x.cpu_max_core_pct >= 95.0 || x.cpu_total_pct >= 90.0),
        gpu_util: med(gpus.iter().map(|g| g.util_pct as f32).collect()),
        gpu_temp: med(gpus.iter().map(|g| g.temp_c as f32).collect()),
        gpu_core_mhz: med(gpus.iter().map(|g| g.core_mhz as f32).collect()),
        cpu_perf: med(samples.iter().map(|s| s.cpu_perf_pct).collect()),
        hard_faults: med(samples.iter().map(|s| s.hard_faults_per_s).collect()),
        cpu_total: med(samples.iter().map(|s| s.cpu_total_pct).collect()),
    }
}

pub struct TelemetryWindow<'a> {
    pub samples: Vec<&'a Sample>,
    /// Process snapshots near the event (±5 s, since they are taken every 5 s).
    pub procs: Vec<&'a ProcSnapshot>,
    /// The last snapshot before `procs`, used as the "before" reference.
    pub procs_before: Option<&'a ProcSnapshot>,
    pub markers: Vec<&'a Marker>,
    /// Video-memory snapshots near the event (±5 s).
    pub vram: Vec<&'a VramSnapshot>,
}

/// Samples, process snapshots and markers pulled out of a session once, sorted by time,
/// so each event's window is a binary search instead of a scan of every record.
pub struct TelemetryIndex<'a> {
    samples: Vec<&'a Sample>,
    procs: Vec<&'a ProcSnapshot>,
    markers: Vec<&'a Marker>,
    vram: Vec<&'a VramSnapshot>,
}

impl<'a> TelemetryIndex<'a> {
    pub fn new(s: &'a Session) -> Self {
        let mut idx = TelemetryIndex { samples: vec![], procs: vec![], markers: vec![], vram: vec![] };
        for r in &s.records {
            match r {
                Record::Sample(x) => idx.samples.push(x),
                Record::Procs(p) => idx.procs.push(p),
                Record::Marker(m) => idx.markers.push(m),
                Record::Vram(v) => idx.vram.push(v),
                Record::Frame(_) => {}
            }
        }
        idx.samples.sort_by(|a, b| a.t_ms.total_cmp(&b.t_ms));
        idx.procs.sort_by(|a, b| a.t_ms.total_cmp(&b.t_ms));
        idx.markers.sort_by(|a, b| a.t_ms.total_cmp(&b.t_ms));
        idx.vram.sort_by(|a, b| a.t_ms.total_cmp(&b.t_ms));
        idx
    }
}

fn range<'a, T>(v: &[&'a T], t: impl Fn(&T) -> f64, a: f64, b: f64) -> Vec<&'a T> {
    let lo = v.partition_point(|x| t(x) < a);
    let hi = v.partition_point(|x| t(x) <= b);
    v[lo..hi.max(lo)].to_vec()
}

pub fn window_for<'a>(idx: &TelemetryIndex<'a>, ev: &Event, th: &Thresholds) -> TelemetryWindow<'a> {
    let (a, b) = (ev.start_ms - th.event_window_before_s * 1000.0, ev.end_ms + th.event_window_after_s * 1000.0);
    let (pa, pb) = (ev.start_ms - 5000.0, ev.end_ms + 5000.0);
    let before = idx.procs.partition_point(|p| p.t_ms < pa);
    TelemetryWindow {
        samples: range(&idx.samples, |x| x.t_ms, a, b),
        procs: range(&idx.procs, |x| x.t_ms, pa, pb),
        procs_before: before.checked_sub(1).map(|i| idx.procs[i]),
        markers: range(&idx.markers, |x| x.t_ms, a, b),
        vram: range(&idx.vram, |x| x.t_ms, pa, pb),
    }
}
