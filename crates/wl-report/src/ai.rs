//! "Copy for AI": the diagnosis as Markdown, led by a ready-made prompt.
use std::fmt::Write;
use wl_core::analysis::rules::Culprit;
use wl_core::analysis::verdict::Confidence;
use wl_core::analysis::{Analysis, EventKind};
use wl_core::model::{DriveKind, SessionHeader};
use wl_core::text::{
    culprit_text, event_kind_text, evidence_text, finding_text, fmt_clock, fmt_duration, t, Key, Lang,
};

pub const AI_TEXT_LIMIT: usize = 6000;
const MAX_EVENTS: usize = 20;

pub fn confidence_text(lang: Lang, c: Confidence) -> &'static str {
    t(lang, match c {
        Confidence::High => Key::ConfHigh,
        Confidence::Medium => Key::ConfMedium,
        Confidence::Low => Key::ConfLow,
    })
}

pub fn drive_text(lang: Lang, d: DriveKind) -> &'static str {
    t(lang, match d {
        DriveKind::Ssd => Key::DriveSsd,
        DriveKind::Hdd => Key::DriveHdd,
        DriveKind::Unknown => Key::DriveUnknown,
    })
}

fn cell(s: &str) -> String {
    s.replace('|', "/").replace('\n', " ")
}

pub fn ai_text(h: &SessionHeader, a: &Analysis, lang: Lang) -> String {
    let mut head = String::new();
    let sp = &h.specs;
    let _ = writeln!(head, "{}\n", t(lang, Key::AiPromptIntro));

    let _ = writeln!(head, "## System");
    let _ = writeln!(head, "- {}: {} ({} cores / {} threads)", t(lang, Key::SpecCpu), sp.cpu_model, sp.physical_cores, sp.logical_cores);
    let speed = sp.ram_speed_mhz.map(|m| format!(" @ {m} MT/s")).unwrap_or_default();
    let _ = writeln!(head, "- {}: {:.0} GB{}", t(lang, Key::SpecRam), sp.ram_total_mb as f32 / 1024.0, speed);
    match &sp.gpu {
        Some(g) => {
            let pcie = match (g.pcie_gen, g.pcie_width) {
                (Some(gen), Some(w)) => format!(", PCIe {gen}.0 x{w}"),
                _ => String::new(),
            };
            let _ = writeln!(head, "- {}: {} ({:.0} GB VRAM{pcie})", t(lang, Key::SpecGpu), g.name, g.vram_total_mb as f32 / 1024.0);
            let _ = writeln!(head, "- {}: {}", t(lang, Key::SpecDriver), g.driver_version);
        }
        None => {
            let _ = writeln!(head, "- {}: {}", t(lang, Key::SpecGpu), t(lang, Key::GpuDataUnavailable));
        }
    }
    let _ = writeln!(head, "- {}: {}", t(lang, Key::SpecWindows), sp.windows_build);
    if let Some(hz) = sp.refresh_hz {
        let _ = writeln!(head, "- {}: {hz} Hz", t(lang, Key::SpecDisplay));
    }
    if let Some(p) = &sp.power_plan {
        let _ = writeln!(head, "- {}: {p}", t(lang, Key::SpecPowerPlan));
    }
    let _ = writeln!(head, "- {}: {}\n", t(lang, Key::SpecGameDrive), drive_text(lang, sp.game_drive));

    let s = &a.summary;
    let count = |f: fn(&EventKind) -> bool| a.events.iter().filter(|e| f(&e.kind)).count();
    let _ = writeln!(head, "## Session");
    let _ = writeln!(head, "- {}: {} ({})", t(lang, Key::ColGame), h.game.display_name, h.game.exe);
    let _ = writeln!(head, "- {}: {}", t(lang, Key::Duration), fmt_duration(lang, s.duration_s));
    if s.insufficient {
        let _ = writeln!(head, "- {}", t(lang, Key::NotEnoughData));
    } else {
        let _ = writeln!(head, "- {}: {:.0} · {}: {:.0} · median frame time: {:.1} ms", t(lang, Key::AvgFps), s.avg_fps, t(lang, Key::Low1Fps), s.p1_low_fps, s.median_frame_ms);
    }
    let _ = writeln!(
        head,
        "- {}: {} · {}: {} · {}: {}\n",
        t(lang, Key::Stutters),
        count(|k| matches!(k, EventKind::Stutter)),
        t(lang, Key::LowFpsPeriods),
        count(|k| matches!(k, EventKind::LowFps)),
        t(lang, Key::Crashes),
        count(|k| matches!(k, EventKind::Crash(_)))
    );

    let _ = writeln!(head, "## Verdict");
    if let Some(c) = &a.verdict.crash {
        let cause = if c.culprit == Culprit::Unknown { t(lang, Key::CrashNoCause).to_string() } else { format!("{}: {}", t(lang, Key::CrashCauseLabel), culprit_text(lang, c.culprit).title) };
        let _ = writeln!(head, "- **{}** ({}). {cause}", t(lang, wl_core::text::crash_key(&c.kind)), fmt_clock(c.t_ms));
    }
    match a.verdict.top {
        None => {
            let k = if a.verdict.crash.is_some() { Key::NoProblemsDetail } else { Key::NoProblems };
            let _ = writeln!(head, "- {}", t(lang, k));
        }
        Some(top) => {
            let ct = culprit_text(lang, top);
            let conf = a.verdict.confidence.map(|c| format!(" ({})", confidence_text(lang, c))).unwrap_or_default();
            let _ = writeln!(head, "- {}: **{}**{conf}. {}", t(lang, Key::VerdictLikely), ct.title, ct.what);
            let total: f32 = a.verdict.ranked.iter().filter(|r| r.culprit != Culprit::OnIntegratedGpu).map(|r| r.lost_ms).sum();
            for r in &a.verdict.ranked {
                let share = if total > 0.0 { (r.lost_ms / total * 100.0).min(100.0) } else { 0.0 };
                let _ = writeln!(head, "  - {}: {:.0}% · {}× · {:.1} s", culprit_text(lang, r.culprit).title, share, r.events, r.lost_ms / 1000.0);
            }
        }
    }
    head.push('\n');

    if !a.findings.is_empty() {
        let _ = writeln!(head, "## Findings");
        for f in &a.findings {
            let _ = writeln!(head, "- {}", finding_text(lang, f));
        }
        head.push('\n');
    }

    let b = &a.baseline;
    let mut tail = String::new();
    let _ = writeln!(tail, "\n## Baseline (normal state during the session)");
    let _ = writeln!(
        tail,
        "- GPU: {:.0}% · {:.0} °C · {:.0} MHz\n- CPU: {:.0}% · speed {:.0}%\n- Hard page faults: {:.0}/s",
        b.gpu_util, b.gpu_temp, b.gpu_core_mhz, b.cpu_total, b.cpu_perf, b.hard_faults
    );
    let _ = writeln!(tail, "- {}", wl_core::text::self_usage_sentence(lang, a.self_usage.avg_cpu_pct, a.self_usage.max_working_set_mb));

    let mut events: Vec<_> = a.events.iter().collect();
    events.sort_by(|x, y| y.lost_ms.total_cmp(&x.lost_ms).then(x.start_ms.total_cmp(&y.start_ms)));
    events.truncate(MAX_EVENTS);
    let mut rows: Vec<String> = events
        .iter()
        .map(|e| {
            let c = &e.culprits.first();
            let culprit = c.map(|c| culprit_text(lang, c.culprit).title).unwrap_or("");
            let ev: Vec<String> = c.map(|c| c.evidence.iter().map(|x| evidence_text(lang, x)).collect()).unwrap_or_default();
            let worst = if matches!(e.kind, EventKind::Crash(_)) { "—".to_string() } else { format!("{:.0} ms", e.worst_frame_ms) };
            format!("| {} | {} | {} | {} | {} |", fmt_clock(e.start_ms), event_kind_text(lang, &e.kind), worst, cell(culprit), cell(&ev.join("; ")))
        })
        .collect();

    let table_head = if rows.is_empty() {
        String::new()
    } else {
        format!(
            "## Events\n| {} | {} | {} | {} | {} |\n|---|---|---|---|---|\n",
            t(lang, Key::ColTime),
            t(lang, Key::ColKind),
            t(lang, Key::ColWorstFrame),
            t(lang, Key::ColCulprit),
            t(lang, Key::ColEvidence)
        )
    };
    loop {
        let body = if rows.is_empty() { String::new() } else { format!("{table_head}{}\n", rows.join("\n")) };
        let out = format!("{head}{body}{tail}");
        if out.chars().count() <= AI_TEXT_LIMIT || rows.is_empty() {
            return out.chars().take(AI_TEXT_LIMIT).collect();
        }
        rows.pop();
    }
}
