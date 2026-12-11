//! Lucas's second session: video memory stayed ~15.3 of 15.9 GB with no AI job visibly running.
//! The report must say which app held it.
use wl_core::analysis::analyze;
use wl_core::analysis::rules::{Culprit, Evidence};
use wl_core::analysis::verdict::Finding;
use wl_core::format::{read_session, SessionWriter};
use wl_core::model::{Record, VramSnapshot, VramUse};
use wl_core::synth::SessionBuilder;
use wl_core::thresholds::Thresholds;

fn holders(game_mb: u32, py_mb: u32) -> Vec<VramUse> {
    vec![VramUse { name: "Overwatch.exe".into(), mb: game_mb }, VramUse { name: "python.exe".into(), mb: py_mb }]
}

fn full_vram_session() -> SessionBuilder {
    let mut b = SessionBuilder::new("Overwatch", 600.0, 120.0).sample_between(0.0, 600.0, |s| {
        if let Some(g) = s.gpu.as_mut() {
            g.vram_used_mb = 15_600;
        }
    });
    for t in (0..600).step_by(5) {
        b = b.vram_at(t as f64, holders(6_000, 8_500));
    }
    for t in [100.0, 200.0, 300.0, 400.0] {
        b = b.frame_spike(t, 120.0);
    }
    b
}

#[test]
fn background_app_holding_vram_is_named() {
    let a = analyze(&full_vram_session().build(), &Thresholds::default());
    assert!(
        a.findings.iter().any(|f| matches!(f, Finding::BackgroundVram { name, avg_mb } if name == "python.exe" && *avg_mb >= 8_000)),
        "{:?}",
        a.findings
    );
    let ev: Vec<_> = a.events.iter().filter(|e| e.culprits[0].culprit == Culprit::BackgroundApp).collect();
    assert!(!ev.is_empty(), "{:?}", a.events.iter().map(|e| &e.culprits).collect::<Vec<_>>());
    assert!(ev[0].culprits[0].evidence.iter().any(|e| matches!(e, Evidence::VramHolder { name, mb } if name == "python.exe" && *mb == 8_500)));
}

#[test]
fn game_holding_its_own_vram_is_not_a_background_app() {
    let mut b = SessionBuilder::new("Overwatch", 600.0, 120.0);
    for t in (0..600).step_by(5) {
        b = b.vram_at(t as f64, holders(14_000, 300));
    }
    let a = analyze(&b.build(), &Thresholds::default());
    assert!(!a.findings.iter().any(|f| matches!(f, Finding::BackgroundVram { .. })), "{:?}", a.findings);
}

#[test]
fn vram_record_round_trips() {
    let s = full_vram_session().build();
    let mut w = SessionWriter::new(Vec::new(), &s.header).unwrap();
    let rec = Record::Vram(VramSnapshot { t_ms: 5000.0, top: holders(1, 2) });
    w.write(&rec).unwrap();
    let back = read_session(&w.into_inner().unwrap()[..]).unwrap();
    assert_eq!(back.records, vec![rec]);
}

/// Lucas's PC: dwm.exe reported 8.9 GB (the desktop's shared surfaces), python.exe 11.9 GB.
#[test]
fn compositor_vram_is_never_blamed() {
    let mut b = SessionBuilder::new("Overwatch", 600.0, 120.0);
    for t in (0..600).step_by(5) {
        b = b.vram_at(t as f64, vec![VramUse { name: "dwm.exe".into(), mb: 9_000 }]);
    }
    let a = analyze(&b.build(), &Thresholds::default());
    assert!(!a.findings.iter().any(|f| matches!(f, Finding::BackgroundVram { .. })), "{:?}", a.findings);
}
