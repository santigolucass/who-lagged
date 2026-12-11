//! Frame statistics, stutter and low-FPS detection.
use super::{Event, EventKind, Summary};
use crate::format::Session;
use crate::model::{FrameRec, MarkerKind, Record};
use crate::model::record_time;
use crate::thresholds::Thresholds;
use std::collections::VecDeque;

/// Time ranges (ms) used by the analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct Ranges {
    /// Recording minus paused periods.
    pub active: Vec<(f64, f64)>,
    /// `active` minus the warm-up, unless that leaves too little; then equal to `active`.
    pub analysis: Vec<(f64, f64)>,
    pub end_ms: f64,
}

fn total(r: &[(f64, f64)]) -> f64 {
    r.iter().map(|(a, b)| b - a).sum()
}

fn inside(r: &[(f64, f64)], t: f64) -> bool {
    r.iter().any(|(a, b)| t >= *a && t < *b)
}

/// Frames with a finite, positive frame time, sorted by time.
pub fn valid_frames(s: &Session) -> Vec<FrameRec> {
    let mut v: Vec<FrameRec> = s
        .records
        .iter()
        .filter_map(|r| match r {
            Record::Frame(f) if f.frame_ms.is_finite() && f.frame_ms > 0.0 && f.t_ms.is_finite() => Some(*f),
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.t_ms.total_cmp(&b.t_ms));
    v
}

pub fn active_ranges(s: &Session, end_ms: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut start = Some(0.0);
    for r in &s.records {
        if let Record::Marker(m) = r {
            match m.kind {
                MarkerKind::Paused => {
                    if let Some(a) = start.take() {
                        if m.t_ms > a {
                            out.push((a, m.t_ms));
                        }
                    }
                }
                MarkerKind::Resumed => {
                    if start.is_none() {
                        start = Some(m.t_ms);
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(a) = start {
        if end_ms > a {
            out.push((a, end_ms));
        }
    }
    out
}

/// Spans where the game presented no frames: gaps of at least `not_drawing_gap_s` between two
/// frames (the frame that ends the gap included), and the end of the session after the last frame.
pub fn not_drawing(frames: &[FrameRec], end_ms: f64, th: &Thresholds) -> Vec<(f64, f64)> {
    const EPS: f64 = 1e-3;
    let gap = th.not_drawing_gap_s * 1000.0;
    let mut out = Vec::new();
    let Some(first) = frames.first() else { return out };
    if first.t_ms >= gap {
        out.push((0.0, first.t_ms + EPS));
    }
    for w in frames.windows(2) {
        if w[1].t_ms - w[0].t_ms >= gap {
            out.push((w[0].t_ms + EPS, w[1].t_ms + EPS));
        }
    }
    let last = frames[frames.len() - 1].t_ms;
    if end_ms - last >= th.not_drawing_tail_s * 1000.0 {
        out.push((last + EPS, end_ms));
    }
    out
}

/// `ranges` minus `cut`.
fn subtract(ranges: &[(f64, f64)], cut: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = ranges.to_vec();
    for &(ca, cb) in cut {
        out = out
            .into_iter()
            .flat_map(|(a, b)| {
                let mut v = Vec::new();
                if ca > a {
                    v.push((a, ca.min(b)));
                }
                if cb < b {
                    v.push((cb.max(a), b));
                }
                v.into_iter().filter(|(x, y)| y > x)
            })
            .collect();
    }
    out
}

pub fn analysis_ranges(s: &Session, frames: &[FrameRec], th: &Thresholds) -> Ranges {
    let end_rec = s.records.iter().map(record_time).filter(|t| t.is_finite()).fold(0.0, f64::max);
    let end_ms = frames.last().map(|f| f.t_ms).unwrap_or(0.0).max(end_rec);
    let active = active_ranges(s, end_ms);
    let warm = th.warmup_s * 1000.0;
    let drawing = subtract(&active, &not_drawing(frames, end_ms, th));
    let trimmed: Vec<(f64, f64)> = drawing
        .iter()
        .filter_map(|&(a, b)| {
            let a2 = a.max(warm);
            (b > a2).then_some((a2, b))
        })
        .collect();
    let analysis = if total(&trimmed) >= th.min_recorded_s * 1000.0 { trimmed } else { drawing };
    Ranges { active, analysis, end_ms }
}

pub fn frame_summary(frames: &[FrameRec], r: &Ranges, th: &Thresholds) -> Summary {
    let used: Vec<f32> = frames.iter().filter(|f| inside(&r.analysis, f.t_ms)).map(|f| f.frame_ms).collect();
    let recorded_s = total(&r.active) / 1000.0;
    let analysis_s = total(&r.analysis) / 1000.0;
    let insufficient = used.is_empty() || recorded_s < th.min_recorded_s;
    let mut s = Summary {
        duration_s: r.end_ms / 1000.0,
        recorded_s,
        avg_fps: 0.0,
        p1_low_fps: 0.0,
        median_frame_ms: 0.0,
        frame_count: frames.iter().filter(|f| inside(&r.active, f.t_ms)).count() as u64,
        insufficient,
    };
    if used.is_empty() || analysis_s <= 0.0 {
        return s;
    }
    s.avg_fps = (used.len() as f64 / analysis_s) as f32;
    let mut sorted = used.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    // 1% low: fps at the 99th-percentile frame time (by count).
    let idx = ((sorted.len() as f64 * 0.99).ceil() as usize).saturating_sub(1).min(sorted.len() - 1);
    s.p1_low_fps = 1000.0 / sorted[idx];
    // Time-weighted median: the frame time under which half of the play time was spent,
    // so a short uncapped menu can't drag the median down.
    let half: f64 = sorted.iter().map(|&v| v as f64).sum::<f64>() / 2.0;
    let mut acc = 0.0;
    for &v in &sorted {
        acc += v as f64;
        if acc >= half {
            s.median_frame_ms = v;
            break;
        }
    }
    s
}

fn median(v: &mut [f32]) -> f32 {
    let mid = v.len() / 2;
    let (_, m, _) = v.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    *m
}

pub fn detect_stutters(frames: &[FrameRec], r: &Ranges, sum: &Summary, th: &Thresholds) -> Vec<Event> {
    if sum.insufficient {
        return Vec::new();
    }
    let win_ms = th.stutter_window_s * 1000.0;
    let merge_ms = th.stutter_merge_s * 1000.0;
    let mut window: VecDeque<(f64, f32)> = VecDeque::new();
    let mut scratch: Vec<f32> = Vec::new();
    let mut med: Option<f32> = None;
    let mut next_recompute = f64::MIN;
    let mut events: Vec<Event> = Vec::new();

    for f in frames {
        if !inside(&r.active, f.t_ms) {
            continue;
        }
        // The window is the 2 s before this frame *started*, so a long hang is still
        // compared with the frames that came right before it.
        let frame_start = f.t_ms - f.frame_ms as f64;
        while window.front().is_some_and(|(t, _)| *t < frame_start - win_ms) {
            window.pop_front();
        }
        if f.t_ms >= next_recompute || f.frame_ms as f64 > 250.0 {
            med = if window.len() >= 5 {
                scratch.clear();
                scratch.extend(window.iter().map(|(_, v)| *v));
                Some(median(&mut scratch))
            } else {
                None
            };
            next_recompute = f.t_ms + 250.0;
        }
        if let (Some(m), true) = (med, inside(&r.analysis, f.t_ms)) {
            if f.frame_ms > (th.stutter_ratio * m).max(m + th.stutter_abs_ms) {
                let start = f.t_ms - f.frame_ms as f64;
                let lost = f.frame_ms - m;
                match events.last_mut() {
                    Some(e) if start - e.end_ms < merge_ms => {
                        e.end_ms = f.t_ms;
                        e.lost_ms += lost;
                        e.worst_frame_ms = e.worst_frame_ms.max(f.frame_ms);
                    }
                    _ => events.push(Event {
                        id: 0,
                        kind: EventKind::Stutter,
                        start_ms: start,
                        end_ms: f.t_ms,
                        lost_ms: lost,
                        worst_frame_ms: f.frame_ms,
                        min_fps: None,
                        culprits: Vec::new(),
                    }),
                }
            }
        }
        window.push_back((f.t_ms, f.frame_ms));
    }
    events
}

pub fn detect_low_fps(frames: &[FrameRec], r: &Ranges, sum: &Summary, _stutters: &[Event], th: &Thresholds) -> Vec<Event> {
    if sum.insufficient || sum.median_frame_ms <= 0.0 {
        return Vec::new();
    }
    let median_fps = 1000.0 / sum.median_frame_ms;
    let floor = if median_fps >= th.lowfps_floor_applies_fps { th.lowfps_floor_fps } else { 0.0 };
    let thr = (th.lowfps_ratio * median_fps).max(floor);
    let half = ((th.lowfps_window_s / 2.0).floor() as usize).max(0);
    let min_buckets = th.lowfps_min_s.ceil() as usize;
    // Spans of single frames ≥ 1 s are hangs (already stutters), not low-FPS periods.
    let hangs: Vec<(f64, f64)> =
        frames.iter().filter(|f| f.frame_ms >= 1000.0).map(|f| (f.t_ms - f.frame_ms as f64, f.t_ms)).collect();

    let mut events = Vec::new();
    for &(a, b) in &r.analysis {
        // 1-second buckets; None = excluded (overlaps a hang).
        let n = ((b - a) / 1000.0).floor() as usize;
        let mut counts: Vec<Option<f32>> = Vec::with_capacity(n);
        let lo = frames.partition_point(|f| f.t_ms < a);
        let mut i = lo;
        for k in 0..n {
            let (s, e) = (a + k as f64 * 1000.0, a + (k + 1) as f64 * 1000.0);
            let mut c = 0u32;
            while i < frames.len() && frames[i].t_ms < e {
                if frames[i].t_ms >= s {
                    c += 1;
                }
                i += 1;
            }
            let hang = hangs.iter().any(|(hs, he)| *hs < e && *he > s);
            counts.push(if hang { None } else { Some(c as f32) });
        }
        // Centered rolling mean over the window; a bucket is low if that mean is under the threshold.
        let low: Vec<bool> = (0..n)
            .map(|k| {
                if counts[k].is_none() {
                    return false;
                }
                let from = k.saturating_sub(half);
                let to = (k + half).min(n.saturating_sub(1));
                let vals: Vec<f32> = counts[from..=to].iter().flatten().copied().collect();
                !vals.is_empty() && vals.iter().sum::<f32>() / (vals.len() as f32) < thr
            })
            .collect();
        let mut k = 0;
        while k < n {
            if !low[k] {
                k += 1;
                continue;
            }
            let start = k;
            while k < n && low[k] {
                k += 1;
            }
            if k - start >= min_buckets {
                let vals: Vec<f32> = counts[start..k].iter().flatten().copied().collect();
                let avg = vals.iter().sum::<f32>() / vals.len() as f32;
                let min = vals.iter().copied().fold(f32::INFINITY, f32::min);
                let span_ms = (k - start) as f32 * 1000.0;
                events.push(Event {
                    id: 0,
                    kind: EventKind::LowFps,
                    start_ms: a + start as f64 * 1000.0,
                    end_ms: a + k as f64 * 1000.0,
                    lost_ms: span_ms * (1.0 - avg / median_fps).max(0.0),
                    worst_frame_ms: if min > 0.0 { 1000.0 / min } else { 1000.0 },
                    min_fps: Some(min),
                    culprits: Vec::new(),
                });
            }
        }
    }
    events
}

/// Removes 1-s buckets running faster than `uncapped_ratio` × the median FPS (menus,
/// loading screens) from the analysis ranges, unless that would leave too little to analyse.
pub fn exclude_uncapped(frames: &[FrameRec], r: &Ranges, sum: &Summary, th: &Thresholds) -> Ranges {
    if sum.median_frame_ms <= 0.0 {
        return r.clone();
    }
    let limit = (1000.0 / sum.median_frame_ms) * th.uncapped_ratio;
    let mut out: Vec<(f64, f64)> = Vec::new();
    for &(a, b) in &r.analysis {
        let mut k = a;
        let mut i = frames.partition_point(|f| f.t_ms < a);
        while k < b {
            let e = (k + 1000.0).min(b);
            let mut c = 0u32;
            while i < frames.len() && frames[i].t_ms < e {
                c += 1;
                i += 1;
            }
            let fps = c as f32 / ((e - k) / 1000.0) as f32;
            if fps <= limit {
                match out.last_mut() {
                    Some(last) if (last.1 - k).abs() < 1e-6 => last.1 = e,
                    _ => out.push((k, e)),
                }
            }
            k = e;
        }
    }
    if total(&out) >= th.min_recorded_s * 1000.0 {
        Ranges { active: r.active.clone(), analysis: out, end_ms: r.end_ms }
    } else {
        r.clone()
    }
}
