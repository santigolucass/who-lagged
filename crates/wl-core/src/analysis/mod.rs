//! Platform-neutral analysis: detection, culprit scoring, verdict.
pub mod frames;
pub mod rules;
pub mod window;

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
use crate::model::{CrashKind, Marker, MarkerKind, Record};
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

/// Drops records with impossible times (negative, non-finite, or later than `max_session_s`),
/// e.g. a Unix timestamp written where session time was expected.
fn sane(s: &Session, th: &Thresholds) -> Option<Session> {
    let max = th.max_session_s * 1000.0;
    let ok = |r: &Record| {
        let t = crate::model::record_time(r);
        t.is_finite() && (0.0..=max).contains(&t)
    };
    if s.records.iter().all(ok) {
        return None;
    }
    Some(Session { header: s.header.clone(), records: s.records.iter().filter(|r| ok(r)).cloned().collect(), truncated: s.truncated })
}

/// An exit code is a crash only when it is a Windows exception (NTSTATUS error, 0xC0000000 and up);
/// closing a game from Task Manager gives a small code like 1.
pub fn is_crash_exit_code(code: i32) -> bool {
    (code as u32) >= 0xC000_0000
}

fn crash_severity(k: &CrashKind) -> u8 {
    match k {
        CrashKind::PcCrash => 3,
        CrashKind::DriverReset => 2,
        CrashKind::HardwareError => 1,
        CrashKind::GameCrash { .. } => 0,
    }
}

/// When another app held the GPU or its memory for most of the session, "GPU maxed out" and
/// "video memory full" are that app's doing: blame it (applied before weak culprits are dropped,
/// since a condition that lasts all session is otherwise discounted as normal).
fn blame_background_apps(findings: &[verdict::Finding], culprits: &mut [rules::CulpritScore]) {
    for f in findings {
        let (from, evidence) = match f {
            verdict::Finding::BackgroundGpu { name, avg_pct } => (
                Culprit::GpuMaxed,
                rules::Evidence::BackgroundProc { name: name.clone(), cpu_pct: 0.0, disk_mb_s: 0.0, gpu_pct: *avg_pct },
            ),
            verdict::Finding::BackgroundVram { name, avg_mb } => {
                (Culprit::VramFull, rules::Evidence::VramHolder { name: name.clone(), mb: *avg_mb })
            }
            _ => continue,
        };
        for c in culprits.iter_mut().filter(|c| c.culprit == from) {
            c.culprit = Culprit::BackgroundApp;
            c.score = c.score.max(0.75);
            if !c.evidence.contains(&evidence) {
                c.evidence.push(evidence.clone());
            }
        }
    }
    culprits.sort_by(|a, b| b.score.total_cmp(&a.score));
}

pub fn analyze(s: &Session, th: &Thresholds) -> Analysis {
    let cleaned = sane(s, th);
    let s = cleaned.as_ref().unwrap_or(s);

    let frames = frames::valid_frames(s);
    let mut ranges = frames::analysis_ranges(s, &frames, th);
    let mut summary = frames::frame_summary(&frames, &ranges, th);
    if !summary.insufficient {
        ranges = frames::exclude_uncapped(&frames, &ranges, &summary, th);
        summary = frames::frame_summary(&frames, &ranges, th);
    }
    let stutters = frames::detect_stutters(&frames, &ranges, &summary, th);
    let low = frames::detect_low_fps(&frames, &ranges, &summary, &stutters, th);
    let base = window::baseline(s, &ranges);

    let mut events: Vec<Event> = stutters.into_iter().chain(low).collect();
    let crash_event = |t_ms: f64, k: CrashKind| Event {
        id: 0,
        kind: EventKind::Crash(k),
        start_ms: t_ms,
        end_ms: t_ms,
        lost_ms: 0.0,
        worst_frame_ms: 0.0,
        min_fps: None,
        culprits: Vec::new(),
    };
    let mut game_crash_marker = false;
    for r in &s.records {
        if let Record::Marker(m) = r {
            if let MarkerKind::Crash(k) = m.kind {
                game_crash_marker |= matches!(k, CrashKind::GameCrash { .. });
                events.push(crash_event(m.t_ms, k));
            }
        }
    }
    if !game_crash_marker {
        let exit = s.records.iter().rev().find_map(|r| match r {
            Record::Marker(Marker { t_ms, kind: MarkerKind::GameExited { exit_code: Some(c) } }) => Some((*t_ms, *c)),
            _ => None,
        });
        if let Some((t, c)) = exit.filter(|(_, c)| is_crash_exit_code(*c)) {
            events.push(crash_event(t, CrashKind::GameCrash { exception_code: Some(c as u32) }));
        }
    }
    events.sort_by(|a, b| a.start_ms.total_cmp(&b.start_ms));
    let findings = verdict::session_findings(s);
    let idx = window::TelemetryIndex::new(s);
    for (i, e) in events.iter_mut().enumerate() {
        e.id = i as u32 + 1;
        let w = window::window_for(&idx, e, th);
        let mut c = rules::score_event(e, &w, &base, &s.header, th);
        blame_background_apps(&findings, &mut c);
        if c.first().is_none_or(|c| c.score < th.culprit_min_score) {
            c = vec![rules::CulpritScore { culprit: Culprit::Unknown, score: 0.0, evidence: Vec::new() }];
        }
        e.culprits = c;
    }

    let mut verdict = verdict::build_verdict(&events, &findings, th);
    verdict.crash = events
        .iter()
        .filter_map(|e| match e.kind {
            EventKind::Crash(k) => Some((k, e)),
            _ => None,
        })
        .max_by_key(|(k, _)| crash_severity(k))
        .map(|(k, e)| verdict::CrashVerdict { kind: k, t_ms: e.start_ms, culprit: e.culprits[0].culprit, score: e.culprits[0].score });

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
