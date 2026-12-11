//! Telemetry around an event, and the session's normal state to compare against.
use super::frames::Ranges;
use super::Event;
use crate::format::Session;
use crate::model::{Marker, ProcSnapshot, Record, Sample};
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
}

fn med(mut v: Vec<f32>) -> f32 {
    v.retain(|x| x.is_finite());
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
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
    Baseline {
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
}

pub fn window_for<'a>(s: &'a Session, ev: &Event, th: &Thresholds) -> TelemetryWindow<'a> {
    let (a, b) = (ev.start_ms - th.event_window_before_s * 1000.0, ev.end_ms + th.event_window_after_s * 1000.0);
    let (pa, pb) = (ev.start_ms - 5000.0, ev.end_ms + 5000.0);
    let mut w = TelemetryWindow { samples: vec![], procs: vec![], procs_before: None, markers: vec![] };
    for r in &s.records {
        match r {
            Record::Sample(x) if x.t_ms >= a && x.t_ms <= b => w.samples.push(x),
            Record::Procs(p) if p.t_ms >= pa && p.t_ms <= pb => w.procs.push(p),
            Record::Procs(p) if p.t_ms < pa => w.procs_before = Some(p),
            Record::Marker(m) if m.t_ms >= a && m.t_ms <= b => w.markers.push(m),
            _ => {}
        }
    }
    w
}
