//! Every user-facing string, in English and Brazilian Portuguese.
//! Analysis code emits IDs and numbers; only this module turns them into words.
mod en;
mod pt_br;

use crate::analysis::rules::{Culprit, Evidence};
use crate::analysis::verdict::Finding;
use crate::analysis::EventKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    En,
    PtBr,
}

impl Lang {
    /// Windows display language tag (e.g. "pt-BR") → report language.
    pub fn from_windows_locale(tag: &str) -> Lang {
        let t = tag.to_ascii_lowercase();
        if t == "pt" || t.starts_with("pt-") || t.starts_with("pt_") {
            Lang::PtBr
        } else {
            Lang::En
        }
    }
    pub fn code(&self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::PtBr => "pt-BR",
        }
    }
}

macro_rules! keys {
    ($($k:ident),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Key { $($k),* }
        pub const ALL_KEYS: &[Key] = &[$(Key::$k),*];
    };
}

keys!(
    VerdictLikely, ConfHigh, ConfMedium, ConfLow, NoProblems, NoProblemsDetail, NotEnoughData, GpuDataUnavailable,
    AvgFps, Low1Fps, Duration, Stutters, LowFpsPeriods, Crashes, WhatYouCanTry, WhyItMatters, OtherFindings,
    AdvancedDetails, EventTable, ColTime, ColKind, ColWorstFrame, ColCulprit, ColEvidence, SystemSpecs, SelfUsage,
    CopyForAi, Copied, PausedRange, History, ReportTruncated, AiPromptIntro, FpsTimeline, KindStutter, KindLowFps,
    KindCrash, ChartGpuTemp, ChartGpuClock, ChartGpuUtil, ChartVram, ChartCpu, ChartRam, ChartDisk, SpecCpu, SpecRam,
    SpecGpu, SpecDriver, SpecWindows, SpecDisplay, SpecPowerPlan, SpecGameDrive, DriveSsd, DriveHdd, DriveUnknown,
    HistoryEmpty, ColGame, ColDate, ColResult, Confidence, Legend, CrashGame, CrashDriver, CrashPc, CrashHardware,
    CrashCauseLabel, CrashNoCause, PerformanceHeading, ShortSession, TrayIdle, TrayPause, TrayResume, TrayOpenLast,
    TrayHistory, TrayStartWithWindows, TrayOpenReportOnExit, TrayLanguage, TrayLangAuto, TrayNeverTrack, TrayRecordApp, TrayNoApps, TrayOpenFolder,
    TrayAbout, TrayQuit, AlreadyRunning, AutostartFailed, NoReportYet, AboutText,
);

pub struct CulpritText {
    pub title: &'static str,
    pub what: &'static str,
    pub why: &'static str,
    pub advice: &'static [&'static str],
}

pub fn t(lang: Lang, key: Key) -> &'static str {
    match lang {
        Lang::En => en::key(key),
        Lang::PtBr => pt_br::key(key),
    }
}

pub fn culprit_text(lang: Lang, c: Culprit) -> CulpritText {
    match lang {
        Lang::En => en::culprit(c),
        Lang::PtBr => pt_br::culprit(c),
    }
}

/// Windows' own background services, by exe (lowercase), with what people know them as.
const WINDOWS_SERVICES: &[(&str, &str, &str)] = &[
    ("tiworker.exe", "Windows Update", "Windows Update"),
    ("trustedinstaller.exe", "Windows Update", "Windows Update"),
    ("mousocoreworker.exe", "Windows Update", "Windows Update"),
    ("usoclient.exe", "Windows Update", "Windows Update"),
    ("wuauclt.exe", "Windows Update", "Windows Update"),
    ("msmpeng.exe", "Microsoft Defender antivirus", "antivírus Microsoft Defender"),
    ("mpdefendercoreservice.exe", "Microsoft Defender antivirus", "antivírus Microsoft Defender"),
    ("searchindexer.exe", "Windows Search indexing", "indexação da Pesquisa do Windows"),
    ("searchprotocolhost.exe", "Windows Search indexing", "indexação da Pesquisa do Windows"),
    ("compattelrunner.exe", "Windows compatibility telemetry", "telemetria de compatibilidade do Windows"),
    ("msiexec.exe", "Windows Installer", "Instalador do Windows"),
];

/// A process as people know it: "Windows Update (TiWorker.exe)"; other apps keep their exe name.
pub fn app_name(lang: Lang, exe: &str) -> String {
    let lower = exe.to_ascii_lowercase();
    match WINDOWS_SERVICES.iter().find(|s| s.0 == lower) {
        Some((_, en, pt)) => format!("{} ({exe})", if lang == Lang::PtBr { pt } else { en }),
        None => exe.to_string(),
    }
}

pub fn evidence_text(lang: Lang, e: &Evidence) -> String {
    let named;
    let e = match e {
        Evidence::BackgroundProc { name, cpu_pct, disk_mb_s, gpu_pct } => {
            named = Evidence::BackgroundProc { name: app_name(lang, name), cpu_pct: *cpu_pct, disk_mb_s: *disk_mb_s, gpu_pct: *gpu_pct };
            &named
        }
        Evidence::VramHolder { name, mb } => {
            named = Evidence::VramHolder { name: app_name(lang, name), mb: *mb };
            &named
        }
        _ => e,
    };
    match lang {
        Lang::En => en::evidence(e),
        Lang::PtBr => pt_br::evidence(e),
    }
}

pub fn finding_text(lang: Lang, f: &Finding) -> String {
    let named;
    let f = match f {
        Finding::BackgroundGpu { name, avg_pct } => {
            named = Finding::BackgroundGpu { name: app_name(lang, name), avg_pct: *avg_pct };
            &named
        }
        Finding::BackgroundVram { name, avg_mb } => {
            named = Finding::BackgroundVram { name: app_name(lang, name), avg_mb: *avg_mb };
            &named
        }
        _ => f,
    };
    match lang {
        Lang::En => en::finding(f),
        Lang::PtBr => pt_br::finding(f),
    }
}

/// "11 of 14 problems happened while this was going on."
pub fn explained_sentence(lang: Lang, n: u32, total: u32) -> String {
    match lang {
        Lang::En => format!("{n} of {total} problems happened while this was going on."),
        Lang::PtBr => format!("{n} de {total} problemas aconteceram enquanto isso acontecia."),
    }
}

/// "Who Lagged? used 0.3% CPU and 12 MB of RAM."
pub fn self_usage_sentence(lang: Lang, cpu_pct: f32, mb: f32) -> String {
    match lang {
        Lang::En => format!("Who Lagged? used {cpu_pct:.2}% CPU and {mb:.0} MB of RAM during this session."),
        Lang::PtBr => format!("O Who Lagged? usou {cpu_pct:.2}% da CPU e {mb:.0} MB de RAM nesta sessão."),
    }
}

pub fn event_kind_text(lang: Lang, k: &EventKind) -> &'static str {
    t(
        lang,
        match k {
            EventKind::Stutter => Key::KindStutter,
            EventKind::LowFps => Key::KindLowFps,
            EventKind::Crash(_) => Key::KindCrash,
        },
    )
}

pub fn fmt_duration(_lang: Lang, secs: f64) -> String {
    let s = if secs.is_finite() { secs.max(0.0).round() as u64 } else { 0 };
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

/// "mm:ss" or "h:mm:ss" since session start.
pub fn fmt_clock(ms: f64) -> String {
    let s = if ms.is_finite() { (ms.max(0.0) / 1000.0).floor() as u64 } else { 0 };
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

pub(crate) fn gb(mb: u32) -> f32 {
    mb as f32 / 1024.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayState {
    Idle,
    Recording,
    Paused,
}

/// Tray tooltip / status line, e.g. "Recording Overwatch: 02:05".
pub fn tray_status(lang: Lang, state: TrayState, game: &str, secs: u64) -> String {
    // Whole minutes: the tooltip then changes once a minute (each change is a call into Explorer).
    let m = secs / 60;
    let clock = if m >= 60 { format!("{} h {:02} min", m / 60, m % 60) } else { format!("{m} min") };
    match (lang, state) {
        (_, TrayState::Idle) => t(lang, Key::TrayIdle).to_string(),
        (Lang::En, TrayState::Recording) => format!("Recording {game}: {clock}"),
        (Lang::En, TrayState::Paused) => format!("Paused: {game} ({clock})"),
        (Lang::PtBr, TrayState::Recording) => format!("Gravando {game}: {clock}"),
        (Lang::PtBr, TrayState::Paused) => format!("Pausado: {game} ({clock})"),
    }
}

/// Headline for a crash of this kind.
pub fn crash_key(k: &crate::model::CrashKind) -> Key {
    use crate::model::CrashKind::*;
    match k {
        GameCrash { .. } => Key::CrashGame,
        DriverReset => Key::CrashDriver,
        HardwareError => Key::CrashHardware,
        PcCrash => Key::CrashPc,
    }
}
