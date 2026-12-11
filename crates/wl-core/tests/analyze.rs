use wl_core::analysis::rules::Culprit;
use wl_core::analysis::verdict::{Confidence, Finding};
use wl_core::analysis::{analyze, Analysis, EventKind};
use wl_core::model::*;
use wl_core::synth::SessionBuilder;
use wl_core::thresholds::Thresholds;

fn thermal(b: SessionBuilder, at: f64) -> SessionBuilder {
    b.frame_spike(at, 300.0).sample_between(at - 3.0, at + 1.0, |s| {
        let g = s.gpu.as_mut().unwrap();
        g.throttle = ThrottleFlags(ThrottleFlags::HW_THERMAL);
        g.temp_c = 88;
    })
}

fn disk(b: SessionBuilder, at: f64) -> SessionBuilder {
    b.frame_spike(at, 300.0).sample_between(at - 3.0, at + 1.0, |s| s.disk_active_pct = 99.0)
}

fn run(b: SessionBuilder) -> Analysis {
    analyze(&b.build(), &Thresholds::default())
}

fn all_finite(a: &Analysis) -> bool {
    let s = &a.summary;
    let mut ok = [s.avg_fps, s.p1_low_fps, s.median_frame_ms, a.self_usage.avg_cpu_pct, a.self_usage.max_working_set_mb]
        .iter()
        .all(|v| v.is_finite())
        && s.duration_s.is_finite()
        && s.recorded_s.is_finite();
    for e in &a.events {
        ok &= e.lost_ms.is_finite() && e.worst_frame_ms.is_finite() && e.start_ms.is_finite() && e.end_ms.is_finite();
        ok &= e.culprits.iter().all(|c| c.score.is_finite());
    }
    ok &= a.verdict.ranked.iter().all(|r| r.lost_ms.is_finite());
    ok
}

#[test]
fn thermal_session_verdict_high() {
    let mut b = SessionBuilder::new("G", 300.0, 60.0);
    for i in 0..10 {
        b = thermal(b, 60.0 + i as f64 * 20.0);
    }
    let a = run(b);
    assert_eq!(a.events.iter().filter(|e| matches!(e.kind, EventKind::Stutter)).count(), 10);
    assert_eq!(a.verdict.top, Some(Culprit::GpuThermal));
    assert_eq!(a.verdict.confidence, Some(Confidence::High));
    assert_eq!(a.verdict.ranked[0].events, 10);
    let ids: Vec<u32> = a.events.iter().map(|e| e.id).collect();
    assert_eq!(ids, (1..=10).collect::<Vec<_>>());
}

#[test]
fn mixed_session_medium() {
    let mut b = SessionBuilder::new("G", 300.0, 60.0);
    for i in 0..5 {
        b = thermal(b, 50.0 + i as f64 * 20.0);
        b = disk(b, 60.0 + i as f64 * 20.0);
    }
    let a = run(b);
    assert_eq!(a.verdict.top, Some(Culprit::GpuThermal));
    assert_eq!(a.verdict.confidence, Some(Confidence::Medium));
    assert_eq!(a.verdict.ranked[1].culprit, Culprit::DiskBottleneck);
}

#[test]
fn noise_only_unknown() {
    let a = run(SessionBuilder::new("G", 300.0, 60.0).frame_spike(100.0, 300.0).frame_spike(200.0, 300.0));
    assert_eq!(a.verdict.top, Some(Culprit::Unknown));
    assert_eq!(a.verdict.confidence, None);
    assert!(a.events.iter().all(|e| e.culprits[0].culprit == Culprit::Unknown));
}

#[test]
fn no_events_no_verdict() {
    let a = run(SessionBuilder::new("G", 300.0, 60.0));
    assert!(a.events.is_empty());
    assert_eq!(a.verdict.top, None);
    assert!(a.verdict.ranked.is_empty());
}

#[test]
fn game_crash_finding() {
    let a = run(SessionBuilder::new("G", 300.0, 60.0).marker(299.0, MarkerKind::GameExited { exit_code: Some(-1073741819) }));
    assert!(a.findings.contains(&Finding::GameCrashed { exception_code: Some(0xC0000005) }), "{:?}", a.findings);
    let ok = run(SessionBuilder::new("G", 300.0, 60.0).marker(299.0, MarkerKind::GameExited { exit_code: Some(0) }));
    assert!(!ok.findings.iter().any(|f| matches!(f, Finding::GameCrashed { .. })));
}

#[test]
fn driver_reset_becomes_event_and_finding() {
    let a = run(SessionBuilder::new("G", 300.0, 60.0).marker(150.0, MarkerKind::Crash(CrashKind::DriverReset)));
    assert!(a.findings.contains(&Finding::DriverReset));
    assert!(a.events.iter().any(|e| matches!(e.kind, EventKind::Crash(CrashKind::DriverReset))));
}

#[test]
fn integrated_gpu_finding() {
    let a = run(
        SessionBuilder::new("G", 300.0, 60.0)
            .frame_spike(100.0, 300.0)
            .sample_between(0.0, 300.0, |s| s.gpu.as_mut().unwrap().game_on_this_gpu = Some(false)),
    );
    assert!(a.findings.contains(&Finding::OnIntegratedGpu));
    assert_eq!(a.verdict.top, Some(Culprit::OnIntegratedGpu));
    assert_eq!(a.verdict.ranked[0].culprit, Culprit::OnIntegratedGpu);
}

#[test]
fn gpu_unavailable_and_truncated_findings() {
    let mut s = SessionBuilder::new("G", 300.0, 60.0).no_gpu().build();
    s.truncated = true;
    let a = analyze(&s, &Thresholds::default());
    assert!(a.findings.contains(&Finding::GpuDataUnavailable));
    assert!(a.findings.contains(&Finding::Truncated));
}

#[test]
fn self_usage_averaged() {
    let a = run(SessionBuilder::new("G", 300.0, 60.0).sample_between(100.0, 110.0, |s| s.self_working_set_mb = 14.0));
    assert!((a.self_usage.avg_cpu_pct - 0.3).abs() < 1e-4);
    assert_eq!(a.self_usage.max_working_set_mb, 14.0);
}

#[test]
fn analysis_has_no_nan() {
    assert!(all_finite(&run(SessionBuilder::new("G", 10.0, 60.0))));
    let mut s = SessionBuilder::new("G", 120.0, 60.0).build();
    s.records.clear();
    assert!(all_finite(&analyze(&s, &Thresholds::default())));
    let mut b = SessionBuilder::new("G", 300.0, 60.0);
    for i in 0..5 {
        b = thermal(b, 50.0 + i as f64 * 20.0);
    }
    let a = run(b);
    assert!(all_finite(&a));
    serde_json::to_string(&a).unwrap();
}
