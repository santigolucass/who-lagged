//! Inline SVG charts. Every number written is finite.
use wl_core::analysis::{Analysis, EventKind};
use wl_core::format::Session;
use wl_core::model::{MarkerKind, Record};

pub const MAX_POINTS: usize = 1500;

fn f(v: f64) -> String {
    if v.is_finite() { format!("{v:.1}") } else { "0".into() }
}

fn paused_ranges(s: &Session, end: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut from = None;
    for r in &s.records {
        if let Record::Marker(m) = r {
            match m.kind {
                MarkerKind::Paused if from.is_none() => from = Some(m.t_ms),
                MarkerKind::Resumed => {
                    if let Some(a) = from.take() {
                        out.push((a, m.t_ms));
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(a) = from {
        out.push((a, end));
    }
    out
}

/// FPS per time bucket, with stutters, FPS drops, crashes and paused ranges marked.
/// Highest FPS shown on the timeline's scale.
pub fn timeline_top_fps(s: &Session, a: &Analysis) -> f64 {
    timeline_buckets(s, a).1
}

fn timeline_buckets(s: &Session, a: &Analysis) -> (Vec<f64>, f64, f64, f64) {
    let end = (a.summary.duration_s * 1000.0).max(1.0);
    let bucket = (end / MAX_POINTS as f64).max(1000.0);
    let n = ((end / bucket).ceil() as usize).clamp(1, MAX_POINTS);
    let mut counts = vec![0u32; n];
    for r in &s.records {
        if let Record::Frame(fr) = r {
            if fr.frame_ms.is_finite() && fr.frame_ms > 0.0 && fr.t_ms.is_finite() && fr.t_ms >= 0.0 {
                let i = ((fr.t_ms / bucket) as usize).min(n - 1);
                counts[i] += 1;
            }
        }
    }
    let fps: Vec<f64> = counts.iter().map(|c| *c as f64 / (bucket / 1000.0)).collect();
    let mut sorted = fps.clone();
    sorted.sort_by(|x, y| x.total_cmp(y));
    let p99 = sorted[((sorted.len() as f64 * 0.99) as usize).min(sorted.len() - 1)];
    // Scale to the game's normal FPS, not to an uncapped menu.
    let med = if a.summary.median_frame_ms > 0.0 { 1000.0 / a.summary.median_frame_ms as f64 } else { p99 };
    let top = (p99.min(med * 2.0) * 1.15).max(30.0).round();
    (fps, top, end, bucket)
}

pub fn fps_timeline_svg(s: &Session, a: &Analysis, width: u32, height: u32) -> String {
    let (w, h) = (width as f64, height as f64);
    let (fps, top, end, bucket) = timeline_buckets(s, a);
    let (pad_t, pad_b) = (6.0, 18.0);
    let plot_h = h - pad_t - pad_b;
    let x = |t: f64| (t / end * w).clamp(0.0, w);
    let y = |v: f64| pad_t + plot_h - (v.min(top) / top * plot_h);

    let mut o = format!(
        "<svg class=\"timeline\" viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"none\" role=\"img\">"
    );
    for (pa, pb) in paused_ranges(s, end) {
        o += &format!("<rect class=\"paused\" x=\"{}\" y=\"0\" width=\"{}\" height=\"{}\"/>", f(x(pa)), f((x(pb) - x(pa)).max(1.0)), f(h));
    }
    for e in &a.events {
        if matches!(e.kind, EventKind::LowFps) {
            o += &format!("<rect class=\"drop\" x=\"{}\" y=\"0\" width=\"{}\" height=\"{}\"/>", f(x(e.start_ms)), f((x(e.end_ms) - x(e.start_ms)).max(2.0)), f(h - pad_b));
        }
    }
    if a.summary.median_frame_ms > 0.0 {
        let med = 1000.0 / a.summary.median_frame_ms as f64;
        o += &format!("<line class=\"median\" x1=\"0\" x2=\"{}\" y1=\"{}\" y2=\"{}\"/>", f(w), f(y(med)), f(y(med)));
    }
    let pts: Vec<String> = fps.iter().enumerate().map(|(i, v)| format!("{},{}", f((i as f64 + 0.5) * bucket / end * w), f(y(*v)))).collect();
    o += &format!("<polyline class=\"fps\" points=\"{}\"/>", pts.join(" "));
    for e in &a.events {
        match e.kind {
            EventKind::Stutter => {
                o += &format!("<line class=\"stutter\" x1=\"{0}\" x2=\"{0}\" y1=\"{1}\" y2=\"{2}\"/>", f(x(e.end_ms)), f(h - pad_b - 2.0), f(h - 2.0));
            }
            EventKind::Crash(_) => {
                let (cx, cy) = (x(e.start_ms), h - pad_b / 2.0);
                o += &format!("<path class=\"crash\" d=\"M{} {}l8 8M{} {}l-8 8\"/>", f(cx - 4.0), f(cy - 4.0), f(cx + 4.0), f(cy - 4.0));
            }
            EventKind::LowFps => {}
        }
    }
    o += "</svg>";
    o
}

/// A simple line chart of (time ms, value).
pub fn metric_chart_svg(points: &[(f64, f32)], width: u32, height: u32, end_ms: f64) -> String {
    let pts: Vec<(f64, f32)> = points.iter().copied().filter(|(t, v)| t.is_finite() && v.is_finite()).collect();
    if pts.is_empty() {
        return String::new();
    }
    let step = pts.len().div_ceil(MAX_POINTS).max(1);
    let pts: Vec<(f64, f32)> = pts
        .chunks(step)
        .map(|c| (c.iter().map(|p| p.0).sum::<f64>() / c.len() as f64, c.iter().map(|p| p.1).sum::<f32>() / c.len() as f32))
        .collect();
    let (w, h) = (width as f64, height as f64);
    let min = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min) as f64;
    let max = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max) as f64;
    let (lo, hi) = if (max - min).abs() < 1e-6 { (min - 1.0, max + 1.0) } else { (min, max) };
    let end = end_ms.max(1.0);
    let (pad_t, pad_b) = (6.0, 6.0);
    let xy: Vec<String> = pts
        .iter()
        .map(|(t, v)| format!("{},{}", f(t / end * w), f(pad_t + (h - pad_t - pad_b) * (1.0 - (*v as f64 - lo) / (hi - lo)))))
        .collect();
    format!(
        "<svg class=\"metric\" viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"none\" role=\"img\"><polyline class=\"line\" points=\"{}\"/></svg>",
        xy.join(" ")
    )
}
