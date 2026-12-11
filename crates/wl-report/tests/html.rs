mod common;
use common::*;
use wl_core::model::MarkerKind;
use wl_core::synth::SessionBuilder;
use wl_core::text::{culprit_text, t, Key, Lang};
use wl_core::analysis::rules::Culprit;
use wl_report::render_html;

fn html_for(s: &wl_core::format::Session, lang: Lang) -> String {
    render_html(s, &analyzed(s), lang)
}

#[test]
fn report_contains_verdict() {
    let h = html_for(&thermal_session(), Lang::En);
    assert!(h.starts_with("<!DOCTYPE html>"));
    assert!(h.contains(culprit_text(Lang::En, Culprit::GpuThermal).title));
    assert!(h.contains(t(Lang::En, Key::ConfHigh)));
    assert!(h.contains(t(Lang::En, Key::CopyForAi)));
    assert!(h.contains("8 of 9 problems"));
    assert!(h.contains("<html lang=\"en\""));
}

#[test]
fn report_pt() {
    let h = html_for(&thermal_session(), Lang::PtBr);
    assert!(h.contains("<html lang=\"pt-BR\""));
    assert!(h.contains(culprit_text(Lang::PtBr, Culprit::GpuThermal).title));
    assert!(h.contains(t(Lang::PtBr, Key::CopyForAi)));
}

#[test]
fn report_self_contained() {
    let h = html_for(&thermal_session(), Lang::En);
    for bad in ["http://", "https://", "<script src", "<link", "@import", "url("] {
        assert!(!h.contains(bad), "found {bad}");
    }
}

#[test]
fn game_name_escaped() {
    let s = SessionBuilder::new("<script>alert(1)</script> & \"x\"", 120.0, 60.0).build();
    let h = html_for(&s, Lang::En);
    assert!(!h.contains("<script>alert(1)</script>"));
    assert!(h.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;x&quot;"));
}

#[test]
fn ai_text_textarea_cannot_break_out() {
    let s = SessionBuilder::new("</textarea><b>x</b>", 120.0, 60.0).build();
    let h = html_for(&s, Lang::En);
    assert!(!h.contains("</textarea><b>x</b>"));
}

#[test]
fn no_gpu_report() {
    let s = SessionBuilder::new("G", 300.0, 60.0).no_gpu().frame_spike(100.0, 300.0).build();
    let h = html_for(&s, Lang::En);
    assert!(h.contains(t(Lang::En, Key::GpuDataUnavailable)));
    assert!(!h.contains(t(Lang::En, Key::ChartGpuTemp)));
    assert!(h.contains(t(Lang::En, Key::ChartCpu)));
}

#[test]
fn insufficient_report() {
    let h = html_for(&SessionBuilder::new("G", 10.0, 60.0).build(), Lang::En);
    assert!(h.contains(t(Lang::En, Key::NotEnoughData)));
}

#[test]
fn no_problems_report() {
    let h = html_for(&SessionBuilder::new("G", 300.0, 60.0).build(), Lang::En);
    assert!(h.contains(t(Lang::En, Key::NoProblems)));
}

#[test]
fn truncated_report() {
    let mut s = thermal_session();
    s.truncated = true;
    assert!(html_for(&s, Lang::En).contains(t(Lang::En, Key::ReportTruncated)));
}

#[test]
fn paused_range_drawn() {
    let s = SessionBuilder::new("G", 300.0, 60.0).marker(100.0, MarkerKind::Paused).marker(150.0, MarkerKind::Resumed).build();
    assert!(html_for(&s, Lang::En).contains("class=\"paused\""));
}

fn polyline_points(h: &str, class: &str) -> usize {
    let tag = format!("<polyline class=\"{class}\" points=\"");
    let start = h.find(&tag).expect("polyline") + tag.len();
    let end = start + h[start..].find('"').unwrap();
    h[start..end].split_whitespace().count()
}

#[test]
fn timeline_points_capped() {
    let s = SessionBuilder::new("Long", 7200.0, 60.0).build();
    let h = html_for(&s, Lang::En);
    let n = polyline_points(&h, "fps");
    assert!(n > 100 && n <= 1500, "{n}");
}

#[test]
fn no_nan_in_output() {
    for s in [thermal_session(), SessionBuilder::new("G", 10.0, 60.0).build(), SessionBuilder::new("G", 300.0, 60.0).no_gpu().build()] {
        let h = html_for(&s, Lang::En);
        assert!(!h.contains("NaN") && !h.contains("inf"), "NaN/inf in output");
    }
}

#[test]
fn write_demo_for_eyeballing() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("demo-thermal.html"), html_for(&thermal_session(), Lang::En)).unwrap();
    std::fs::write(dir.join("demo-thermal-pt.html"), html_for(&thermal_session(), Lang::PtBr)).unwrap();
}
