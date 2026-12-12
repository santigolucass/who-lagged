use wl_core::analysis::rules::{Evidence, ALL_CULPRITS};
use wl_core::analysis::verdict::Finding;
use wl_core::text::{culprit_text, evidence_text, finding_text, fmt_duration, t, Key, Lang, ALL_KEYS};

const LANGS: [Lang; 2] = [Lang::En, Lang::PtBr];

#[test]
fn every_culprit_has_text_in_both_langs() {
    for l in LANGS {
        for c in ALL_CULPRITS {
            let x = culprit_text(l, c);
            assert!(!x.title.is_empty() && !x.what.is_empty() && !x.why.is_empty(), "{l:?} {c:?}");
            assert!((2..=4).contains(&x.advice.len()), "{l:?} {c:?} advice {}", x.advice.len());
        }
    }
    assert_ne!(culprit_text(Lang::En, ALL_CULPRITS[0]).title, culprit_text(Lang::PtBr, ALL_CULPRITS[0]).title);
}

#[test]
fn every_key_has_text_in_both_langs() {
    for l in LANGS {
        for &k in ALL_KEYS {
            assert!(!t(l, k).is_empty(), "{l:?} {k:?}");
        }
    }
    assert_eq!(t(Lang::En, Key::CopyForAi), "Copy for AI");
    assert_eq!(t(Lang::PtBr, Key::CopyForAi), "Copiar para IA");
}

#[test]
fn evidence_formats() {
    assert_eq!(evidence_text(Lang::En, &Evidence::GpuTemp { c: 84 }), "GPU reached 84 °C");
    assert_eq!(evidence_text(Lang::PtBr, &Evidence::GpuTemp { c: 84 }), "A GPU chegou a 84 °C");
    let bg = Evidence::BackgroundProc { name: "chrome.exe".into(), cpu_pct: 40.0, disk_mb_s: 1.0, gpu_pct: 0.0 };
    assert_eq!(evidence_text(Lang::En, &bg), "chrome.exe was using 40% CPU");
    assert_eq!(evidence_text(Lang::PtBr, &bg), "chrome.exe estava usando 40% da CPU");
    assert_eq!(
        evidence_text(Lang::En, &Evidence::VramUsed { used_mb: 11800, total_mb: 12288 }),
        "Video memory 11.5 of 12.0 GB used"
    );
}

#[test]
fn findings_have_text() {
    let all = [
        Finding::OnIntegratedGpu,
        Finding::GameCrashed { exception_code: Some(0xC0000005) },
        Finding::GameCrashed { exception_code: None },
        Finding::DriverReset,
        Finding::HardwareError,
        Finding::PcCrashed,
        Finding::GpuDataUnavailable,
        Finding::Truncated,
    ];
    for l in LANGS {
        for f in &all {
            assert!(!finding_text(l, f).is_empty());
        }
    }
    assert!(finding_text(Lang::En, &all[1]).contains("0xC0000005"));
}

#[test]
fn locale_mapping() {
    assert_eq!(Lang::from_windows_locale("pt-BR"), Lang::PtBr);
    assert_eq!(Lang::from_windows_locale("pt-PT"), Lang::PtBr);
    for tag in ["en-US", "es-ES", ""] {
        assert_eq!(Lang::from_windows_locale(tag), Lang::En);
    }
    assert_eq!(Lang::PtBr.code(), "pt-BR");
    assert_eq!(Lang::En.code(), "en");
}

#[test]
fn durations() {
    assert_eq!(fmt_duration(Lang::En, 4352.0), "1h 12m");
    assert_eq!(fmt_duration(Lang::En, 245.0), "4m 05s");
    assert_eq!(fmt_duration(Lang::PtBr, 45.4), "45s");
}

#[test]
fn tray_status_formats_minutes() {
    use wl_core::text::{tray_status, TrayState};
    // Whole minutes only, so the tooltip (a call into Explorer) changes once a minute, not every second.
    assert_eq!(tray_status(Lang::En, TrayState::Recording, "Overwatch", 125), "Recording Overwatch: 2 min");
    assert_eq!(tray_status(Lang::En, TrayState::Recording, "Overwatch", 179), "Recording Overwatch: 2 min");
    assert_eq!(tray_status(Lang::En, TrayState::Recording, "Overwatch", 20), "Recording Overwatch: 0 min");
    assert_eq!(tray_status(Lang::PtBr, TrayState::Paused, "Overwatch", 3725), "Pausado: Overwatch (1 h 02 min)");
    assert_eq!(tray_status(Lang::En, TrayState::Idle, "", 0), t(Lang::En, Key::TrayIdle));
}

/// Windows' own background services get a name people recognise; the file name stays for searching.
#[test]
fn windows_services_get_friendly_names() {
    use wl_core::text::app_name;
    assert_eq!(app_name(Lang::En, "TiWorker.exe"), "Windows Update (TiWorker.exe)");
    assert_eq!(app_name(Lang::PtBr, "MsMpEng.exe"), "antivírus Microsoft Defender (MsMpEng.exe)");
    assert_eq!(app_name(Lang::En, "python.exe"), "python.exe");
    let e = Evidence::BackgroundProc { name: "TiWorker.exe".into(), cpu_pct: 0.0, disk_mb_s: 248.0, gpu_pct: 0.0 };
    assert_eq!(evidence_text(Lang::PtBr, &e), "Windows Update (TiWorker.exe) estava lendo/gravando 248 MB/s no disco");
}
