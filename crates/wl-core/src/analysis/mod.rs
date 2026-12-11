//! Platform-neutral analysis: detection, culprit scoring, verdict.
pub mod frames;
pub mod rules;
pub mod window;

use crate::model::CrashKind;
use rules::CulpritScore;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub duration_s: f64,
    pub recorded_s: f64,
    pub avg_fps: f32,
    pub p1_low_fps: f32,
    pub median_frame_ms: f32,
    pub frame_count: u64,
    pub insufficient: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    Stutter,
    LowFps,
    Crash(CrashKind),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: u32,
    pub kind: EventKind,
    pub start_ms: f64,
    pub end_ms: f64,
    pub lost_ms: f32,
    pub worst_frame_ms: f32,
    pub min_fps: Option<f32>,
    pub culprits: Vec<CulpritScore>,
}

pub mod verdict;

use crate::format::Session;
use crate::model::{MarkerKind, Record};
use crate::thresholds::Thresholds;
use rules::Culprit;
use verdict::{Finding, Verdict};
use window::Baseline;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SelfUsage {
    pub avg_cpu_pct: f32,
    pub max_working_set_mb: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub summary: Summary,
    pub events: Vec<Event>,
    pub verdict: Verdict,
    pub findings: Vec<Finding>,
    pub self_usage: SelfUsage,
    pub baseline: Baseline,
}

pub fn analyze(s: &Session, th: &Thresholds) -> Analysis {
    let frames = frames::valid_frames(s);
    let ranges = frames::analysis_ranges(s, &frames, th);
    let summary = frames::frame_summary(&frames, &ranges, th);
    let stutters = frames::detect_stutters(&frames, &ranges, &summary, th);
    let low = frames::detect_low_fps(&frames, &ranges, &summary, &stutters, th);
    let base = window::baseline(s, &ranges);

    let mut events: Vec<Event> = stutters.into_iter().chain(low).collect();
    for r in &s.records {
        if let Record::Marker(m) = r {
            if let MarkerKind::Crash(k) = m.kind {
                events.push(Event {
                    id: 0,
                    kind: EventKind::Crash(k),
                    start_ms: m.t_ms,
                    end_ms: m.t_ms,
                    lost_ms: 0.0,
                    worst_frame_ms: 0.0,
                    min_fps: None,
                    culprits: Vec::new(),
                });
            }
        }
    }
    events.sort_by(|a, b| a.start_ms.total_cmp(&b.start_ms));
    for (i, e) in events.iter_mut().enumerate() {
        e.id = i as u32 + 1;
        let w = window::window_for(s, e, th);
        let mut c = rules::score_event(e, &w, &base, &s.header);
        if c.first().is_none_or(|c| c.score < th.culprit_min_score) {
            c = vec![rules::CulpritScore { culprit: Culprit::Unknown, score: 0.0, evidence: Vec::new() }];
        }
        e.culprits = c;
    }

    let findings = verdict::session_findings(s);
    let verdict = verdict::build_verdict(&events, &findings, th);

    let mut cpu = Vec::new();
    let mut ws: f32 = 0.0;
    for r in &s.records {
        if let Record::Sample(x) = r {
            if x.self_cpu_pct.is_finite() {
                cpu.push(x.self_cpu_pct);
            }
            if x.self_working_set_mb.is_finite() {
                ws = ws.max(x.self_working_set_mb);
            }
        }
    }
    let self_usage = SelfUsage {
        avg_cpu_pct: if cpu.is_empty() { 0.0 } else { cpu.iter().sum::<f32>() / cpu.len() as f32 },
        max_working_set_mb: ws,
    };

    Analysis { summary, events, verdict, findings, self_usage, baseline: base }
}
