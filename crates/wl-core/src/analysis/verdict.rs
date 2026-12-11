//! Session verdict, confidence and session-level findings.
use super::rules::Culprit;
use super::Event;
use crate::format::Session;
use crate::model::{CrashKind, MarkerKind, Record};
use crate::thresholds::Thresholds;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RankedCulprit {
    pub culprit: Culprit,
    /// Raw time lost (ms) in the events this culprit explains best.
    pub lost_ms: f32,
    pub events: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    /// None = no problems found.
    pub top: Option<Culprit>,
    /// None when there is no verdict or the verdict is `Unknown`.
    pub confidence: Option<Confidence>,
    pub ranked: Vec<RankedCulprit>,
    /// The most serious crash in the session and its likely cause.
    pub crash: Option<CrashVerdict>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrashVerdict {
    pub kind: CrashKind,
    pub t_ms: f64,
    pub culprit: Culprit,
    pub score: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Finding {
    OnIntegratedGpu,
    GameCrashed { exception_code: Option<u32> },
    DriverReset,
    HardwareError,
    PcCrashed,
    GpuDataUnavailable,
    Truncated,
    /// Another app kept the GPU busy for most of the session (e.g. AI video generation).
    BackgroundGpu { name: String, avg_pct: f32 },
    /// Another app held a lot of video memory for most of the session.
    BackgroundVram { name: String, avg_mb: u32 },
}

pub fn session_findings(s: &Session) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut push = |f: Finding| {
        if !out.contains(&f) {
            out.push(f);
        }
    };
    let mut crash_marker = false;
    let mut exit_code = None;
    for r in &s.records {
        if let Record::Marker(m) = r {
            match m.kind {
                MarkerKind::Crash(CrashKind::GameCrash { exception_code }) => {
                    crash_marker = true;
                    push(Finding::GameCrashed { exception_code });
                }
                MarkerKind::Crash(CrashKind::DriverReset) => push(Finding::DriverReset),
                MarkerKind::Crash(CrashKind::HardwareError) => push(Finding::HardwareError),
                MarkerKind::Crash(CrashKind::PcCrash) => push(Finding::PcCrashed),
                MarkerKind::GameExited { exit_code: c } => exit_code = c,
                _ => {}
            }
        }
    }
    if let Some(c) = exit_code.filter(|c| super::is_crash_exit_code(*c)) {
        if !crash_marker {
            push(Finding::GameCrashed { exception_code: Some(c as u32) });
        }
    }
    let gpus: Vec<_> = s
        .records
        .iter()
        .filter_map(|r| match r {
            Record::Sample(x) => x.gpu.as_ref(),
            _ => None,
        })
        .collect();
    if gpus.is_empty() {
        push(Finding::GpuDataUnavailable);
    } else if s.header.specs.gpu.is_some() {
        let off = gpus.iter().filter(|g| g.game_on_this_gpu == Some(false)).count();
        if off as f32 >= gpus.len() as f32 * 0.8 {
            push(Finding::OnIntegratedGpu);
        }
    }
    if s.truncated {
        push(Finding::Truncated);
    }
    if let Some(f) = background_gpu(s) {
        push(f);
    }
    if let Some(f) = background_vram(s) {
        push(f);
    }
    out
}

/// A non-game process using ≥ 20% of the GPU on average, present in ≥ half of the snapshots.
/// A non-game app holding at least 2 GB of video memory on average, in at least half the snapshots.
fn background_vram(s: &Session) -> Option<Finding> {
    let game = s.header.game.exe.to_ascii_lowercase();
    let mut snaps = 0u32;
    // (name, sum of MB, snapshots seen in); same-name processes added up per snapshot.
    let mut acc: Vec<(String, u64, u32)> = Vec::new();
    for r in &s.records {
        let Record::Vram(v) = r else { continue };
        snaps += 1;
        let mut per_name: Vec<(&str, u64)> = Vec::new();
        for u in &v.top {
            if u.name.to_ascii_lowercase() == game
                || super::rules::is_own_process(&u.name)
                || super::rules::is_system_gpu_process(&u.name)
            {
                continue;
            }
            match per_name.iter_mut().find(|a| a.0.eq_ignore_ascii_case(&u.name)) {
                Some(a) => a.1 += u.mb as u64,
                None => per_name.push((&u.name, u.mb as u64)),
            }
        }
        for (name, mb) in per_name {
            match acc.iter_mut().find(|a| a.0.eq_ignore_ascii_case(name)) {
                Some(a) => {
                    a.1 += mb;
                    a.2 += 1;
                }
                None => acc.push((name.to_string(), mb, 1)),
            }
        }
    }
    acc.into_iter()
        .filter(|a| a.2 as f32 >= snaps as f32 * 0.5)
        .map(|a| (a.0, (a.1 / a.2 as u64) as u32))
        .filter(|a| a.1 >= 2048)
        .max_by_key(|a| a.1)
        .map(|(name, avg_mb)| Finding::BackgroundVram { name, avg_mb })
}

struct ProcGpu<'a> {
    name: &'a str,
    gpu_pct: f32,
}

fn background_gpu(s: &Session) -> Option<Finding> {
    let game = s.header.game.exe.to_ascii_lowercase();
    let mut snaps = 0u32;
    // (name, sum of gpu %, snapshots seen in)
    let mut acc: Vec<(String, f32, u32)> = Vec::new();
    for r in &s.records {
        let Record::Procs(p) = r else { continue };
        snaps += 1;
        // Several processes can share a name (python.exe workers): add them up per snapshot.
        let mut per_name: Vec<(String, f32)> = Vec::new();
        for u in &p.top {
            match per_name.iter_mut().find(|a| a.0.eq_ignore_ascii_case(&u.name)) {
                Some(a) => a.1 += if u.gpu_pct.is_finite() { u.gpu_pct } else { f32::NAN },
                None => per_name.push((u.name.clone(), u.gpu_pct)),
            }
        }
        for u in per_name.iter().map(|(name, gpu_pct)| ProcGpu { name, gpu_pct: *gpu_pct }) {
            if u.name.to_ascii_lowercase() == game
                || super::rules::is_own_process(u.name)
                || super::rules::is_system_gpu_process(u.name)
                || !u.gpu_pct.is_finite()
            {
                continue;
            }
            match acc.iter_mut().find(|a| a.0.eq_ignore_ascii_case(u.name)) {
                Some(a) => {
                    a.1 += u.gpu_pct;
                    a.2 += 1;
                }
                None => acc.push((u.name.to_string(), u.gpu_pct, 1)),
            }
        }
    }
    acc.into_iter()
        .filter(|a| a.2 as f32 >= snaps as f32 * 0.5)
        .map(|a| (a.0, a.1 / a.2 as f32))
        .filter(|a| a.1 >= 20.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, avg_pct)| Finding::BackgroundGpu { name, avg_pct })
}

pub fn build_verdict(events: &[Event], findings: &[Finding], th: &Thresholds) -> Verdict {
    // (culprit, weighted, raw lost, events, score sum)
    let mut acc: Vec<(Culprit, f32, f32, u32, f32)> = Vec::new();
    for e in events.iter().filter(|e| e.lost_ms > 0.0) {
        let Some(c) = e.culprits.first() else { continue };
        let w = if c.culprit == Culprit::Unknown { 1.0 } else { c.score };
        match acc.iter_mut().find(|a| a.0 == c.culprit) {
            Some(a) => {
                a.1 += e.lost_ms * w;
                a.2 += e.lost_ms;
                a.3 += 1;
                a.4 += c.score;
            }
            None => acc.push((c.culprit, e.lost_ms * w, e.lost_ms, 1, c.score)),
        }
    }
    acc.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total_raw: f32 = acc.iter().map(|a| a.2).sum();
    let total_events: u32 = acc.iter().map(|a| a.3).sum();
    let mut ranked: Vec<RankedCulprit> =
        acc.iter().map(|a| RankedCulprit { culprit: a.0, lost_ms: a.2, events: a.3 }).collect();

    if findings.contains(&Finding::OnIntegratedGpu) {
        ranked.insert(0, RankedCulprit { culprit: Culprit::OnIntegratedGpu, lost_ms: total_raw, events: total_events });
        return Verdict { top: Some(Culprit::OnIntegratedGpu), confidence: Some(Confidence::High), ranked, crash: None };
    }
    if acc.is_empty() || total_raw <= 0.0 {
        return Verdict { top: None, confidence: None, ranked, crash: None };
    }
    let best = acc.iter().find(|a| a.0 != Culprit::Unknown && a.2 / total_raw >= 0.25);
    match best {
        None => Verdict { top: Some(Culprit::Unknown), confidence: None, ranked, crash: None },
        Some(a) => {
            let share = a.2 / total_raw;
            let mean = a.4 / a.3 as f32;
            let conf = if share >= th.high_conf_share && mean >= th.high_conf_score {
                Confidence::High
            } else if share >= th.medium_conf_share {
                Confidence::Medium
            } else {
                Confidence::Low
            };
            Verdict { top: Some(a.0), confidence: Some(conf), ranked, crash: None }
        }
    }
}
