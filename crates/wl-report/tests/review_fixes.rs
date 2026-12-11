mod common;
use common::*;
use wl_core::model::*;
use wl_core::synth::SessionBuilder;
use wl_core::text::{t, Key, Lang};
use wl_report::{ai_text, render_html, render_index, IndexEntry};

fn h1(h: &str) -> &str {
    &h[h.find("<h1>").unwrap() + 4..h.find("</h1>").unwrap()]
}

#[test]
fn crash_only_report_leads_with_crash() {
    let s = SessionBuilder::new("G", 300.0, 60.0)
        .marker(299.0, MarkerKind::Crash(CrashKind::GameCrash { exception_code: Some(0xC0000005) }))
        .build();
    let h = render_html(&s, &analyzed(&s), Lang::En);
    assert_eq!(h1(&h), t(Lang::En, Key::CrashGame));
    assert!(!h.contains(t(Lang::En, Key::NoProblems)));
    let ai = ai_text(&s.header, &analyzed(&s), Lang::En);
    assert!(ai.contains(t(Lang::En, Key::CrashGame)));
}

#[test]
fn early_crash_report_is_not_just_not_enough_data() {
    let s = SessionBuilder::new("G", 12.0, 60.0).marker(11.0, MarkerKind::GameExited { exit_code: Some(-1073741819) }).build();
    let h = render_html(&s, &analyzed(&s), Lang::PtBr);
    assert_eq!(h1(&h), t(Lang::PtBr, Key::CrashGame));
}

#[test]
fn crash_plus_stutters_shows_both() {
    let mut s = thermal_session();
    s.records.push(Record::Marker(Marker { t_ms: 590_000.0, kind: MarkerKind::Crash(CrashKind::DriverReset) }));
    let h = render_html(&s, &analyzed(&s), Lang::En);
    assert_eq!(h1(&h), t(Lang::En, Key::CrashDriver));
    assert!(h.contains("Graphics card overheating"));
}

#[test]
fn report_uses_local_time() {
    let s = SessionBuilder::new("G", 60.0, 60.0)
        .header_mut(|h| {
            h.started_at_unix_ms = 1_797_023_040_000; // 21:04 UTC
            h.utc_offset_min = -180;
        })
        .build();
    let h = render_html(&s, &analyzed(&s), Lang::En);
    assert!(h.contains("2026-12-11 18:04"), "local time missing");
}

#[test]
fn uncapped_menu_does_not_flatten_timeline() {
    let s = SessionBuilder::new("G", 600.0, 60.0).fps_between(0.0, 120.0, 1200.0).build();
    let a = analyzed(&s);
    assert!(wl_report::svg::timeline_top_fps(&s, &a) < 200.0);
}

#[test]
fn index_shows_crash_and_short_sessions() {
    let base = IndexEntry {
        dir_name: "a".into(),
        game: "G".into(),
        started_at_unix_ms: 1,
        duration_s: 10.0,
        avg_fps: 0.0,
        top: None,
        confidence: None,
        crash: None,
        insufficient: true,
    };
    let crash = IndexEntry { dir_name: "b".into(), started_at_unix_ms: 2, crash: Some(CrashKind::PcCrash), insufficient: false, ..base.clone() };
    let h = render_index(&[base, crash], Lang::En);
    assert!(h.contains(t(Lang::En, Key::CrashPc)));
    assert!(h.contains(t(Lang::En, Key::ShortSession)));
    assert!(!h.contains(t(Lang::En, Key::NoProblems)));
}
