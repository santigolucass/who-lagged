mod common;
use common::*;
use wl_core::synth::SessionBuilder;
use wl_core::text::{t, Key, Lang};
use wl_report::ai_text;

#[test]
fn ai_thermal_en() {
    let s = thermal_session();
    insta::assert_snapshot!(ai_text(&s.header, &analyzed(&s), Lang::En));
}

#[test]
fn ai_thermal_pt() {
    let s = thermal_session();
    insta::assert_snapshot!(ai_text(&s.header, &analyzed(&s), Lang::PtBr));
}

#[test]
fn ai_under_limit() {
    let mut b = SessionBuilder::new("Busy", 3600.0, 60.0);
    for i in 0..500 {
        b = b.frame_spike(40.0 + i as f64 * 7.0, 300.0);
    }
    let s = b.build();
    let a = analyzed(&s);
    assert!(a.events.len() >= 400, "{}", a.events.len());
    let txt = ai_text(&s.header, &a, Lang::En);
    assert!(txt.chars().count() <= 6000, "{}", txt.chars().count());
    assert!(txt.contains("## Verdict"));
    assert!(txt.contains("## Events"));
}

#[test]
fn ai_insufficient() {
    let s = SessionBuilder::new("Short", 10.0, 60.0).build();
    let txt = ai_text(&s.header, &analyzed(&s), Lang::PtBr);
    assert!(txt.contains(t(Lang::PtBr, Key::NotEnoughData)));
    assert!(txt.starts_with(t(Lang::PtBr, Key::AiPromptIntro)));
}
