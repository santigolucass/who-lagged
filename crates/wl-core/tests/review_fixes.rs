//! Regression tests for the final-review findings.
use wl_core::analysis::rules::Culprit;
use wl_core::analysis::verdict::{Confidence, Finding};
use wl_core::analysis::{analyze, EventKind};
use wl_core::model::*;
use wl_core::retention::session_dir_name;
use wl_core::synth::SessionBuilder;
use wl_core::thresholds::Thresholds;
use std::time::Instant;

fn th() -> Thresholds {
    Thresholds::default()
}

// Finding 1: a crash must become the headline, even in a smooth or very short session.
#[test]
fn crash_only_session_has_crash_verdict() {
    let s = SessionBuilder::new("G", 300.0, 60.0)
        .marker(299.0, MarkerKind::Crash(CrashKind::GameCrash { exception_code: Some(0xC0000005) }))
        .build();
    let a = analyze(&s, &th());
    let c = a.verdict.crash.as_ref().expect("crash verdict");
    assert!(matches!(c.kind, CrashKind::GameCrash { .. }));
}

#[test]
fn early_crash_still_reported() {
    let s = SessionBuilder::new("G", 12.0, 60.0)
        .marker(11.5, MarkerKind::GameExited { exit_code: Some(-1073741819) })
        .build();
    let a = analyze(&s, &th());
    assert!(a.summary.insufficient);
    assert!(a.verdict.crash.is_some());
    assert!(a.events.iter().any(|e| matches!(e.kind, EventKind::Crash(_))));
}

#[test]
fn driver_reset_crash_names_driver_culprit() {
    let s = SessionBuilder::new("G", 300.0, 60.0).marker(150.0, MarkerKind::Crash(CrashKind::DriverReset)).build();
    let c = analyze(&s, &th()).verdict.crash.expect("crash");
    assert_eq!(c.culprit, Culprit::DriverOrHardware);
}

#[test]
fn crash_during_overheating_names_thermal() {
    let s = SessionBuilder::new("G", 300.0, 60.0)
        .sample_between(146.0, 151.0, |s| s.gpu.as_mut().unwrap().throttle = ThrottleFlags(ThrottleFlags::HW_THERMAL))
        .marker(150.0, MarkerKind::Crash(CrashKind::GameCrash { exception_code: None }))
        .build();
    assert_eq!(analyze(&s, &th()).verdict.crash.unwrap().culprit, Culprit::GpuThermal);
}

// Finding 2: one absurd timestamp must not blow up memory or time.
#[test]
fn absurd_timestamps_are_ignored() {
    let mut s = SessionBuilder::new("G", 300.0, 60.0).frame_spike(100.0, 300.0).build();
    s.records.push(Record::Frame(FrameRec { t_ms: 1.8e12, frame_ms: 16.0, gpu_busy_ms: None, displayed: true }));
    let mut smp = wl_core::synth::default_sample(1e15);
    smp.t_ms = 1e15;
    s.records.push(Record::Sample(smp));
    s.records.push(Record::Marker(Marker { t_ms: -5.0e9, kind: MarkerKind::Paused }));
    let t0 = Instant::now();
    let a = analyze(&s, &th());
    assert!(t0.elapsed().as_secs_f64() < 2.0);
    assert!(a.summary.duration_s < 400.0, "{}", a.summary.duration_s);
    assert_eq!(a.events.iter().filter(|e| matches!(e.kind, EventKind::Stutter)).count(), 1);
}

// Finding 3: a condition present all session must not be blamed with high confidence.
#[test]
fn constant_throttle_is_not_high_confidence() {
    let mut b = SessionBuilder::new("G", 600.0, 60.0)
        .sample_between(0.0, 600.0, |s| s.gpu.as_mut().unwrap().throttle = ThrottleFlags(ThrottleFlags::SW_THERMAL));
    for i in 0..10 {
        b = b.frame_spike(60.0 + i as f64 * 50.0, 150.0);
    }
    let a = analyze(&b.build(), &th());
    assert_ne!(a.verdict.confidence, Some(Confidence::High), "{:?}", a.verdict);
}

#[test]
fn constant_busy_core_is_not_blamed() {
    let mut b = SessionBuilder::new("G", 600.0, 60.0).sample_between(0.0, 600.0, |s| {
        s.cpu_max_core_pct = 97.0;
        s.gpu.as_mut().unwrap().util_pct = 80;
    });
    for i in 0..10 {
        b = b.frame_spike(60.0 + i as f64 * 50.0, 150.0);
    }
    let a = analyze(&b.build(), &th());
    assert_ne!(a.verdict.top, Some(Culprit::CpuBottleneck), "{:?}", a.verdict);
}

// Finding 4: analysis must stay fast with thousands of events.
#[test]
#[ignore = "run with --release -- --ignored"]
fn many_events_fast() {
    let mut b = SessionBuilder::new("G", 3600.0, 240.0);
    for i in 0..5000 {
        b = b.frame_spike(31.0 + i as f64 * 0.7, 60.0);
    }
    let s = b.build();
    let t0 = Instant::now();
    let a = analyze(&s, &th());
    let dt = t0.elapsed();
    assert!(a.events.len() >= 4000, "{}", a.events.len());
    assert!(dt.as_secs_f64() < 2.0, "{dt:?}");
}

// Finding 5: uncapped menus must not inflate average FPS or create stutters.
#[test]
fn uncapped_menu_excluded() {
    let s = SessionBuilder::new("G", 600.0, 60.0)
        .fps_between(0.0, 120.0, 1200.0)
        .frame_spike(90.0, 25.0)
        .build();
    let a = analyze(&s, &th());
    assert!((a.summary.avg_fps - 60.0).abs() < 3.0, "avg {}", a.summary.avg_fps);
    assert!(a.events.is_empty(), "{:?}", a.events);
}

// Local time: dates and folder names follow the player's clock.
#[test]
fn local_time_offset_applies() {
    let utc = 1_797_023_040_000; // 2026-12-11 21:04 UTC
    assert_eq!(session_dir_name(utc + (-180) * 60_000, "G"), "2026-12-11_1804_G");
    let h = SessionBuilder::new("G", 60.0, 60.0).header_mut(|h| h.utc_offset_min = -180).build().header;
    assert_eq!(h.local_start_ms(), h.started_at_unix_ms - 180 * 60_000);
}

// A game closed from Task Manager (exit code 1) is not a crash; an exception code is.
#[test]
fn ordinary_nonzero_exit_is_not_crash() {
    let a = analyze(&SessionBuilder::new("G", 300.0, 60.0).marker(299.0, MarkerKind::GameExited { exit_code: Some(1) }).build(), &th());
    assert!(!a.findings.iter().any(|f| matches!(f, Finding::GameCrashed { .. })));
    assert!(a.verdict.crash.is_none());
}

// Our own processes are never the "background app" culprit.
#[test]
fn own_processes_not_blamed() {
    let mut b = SessionBuilder::new("G", 300.0, 60.0);
    for at in [100.0, 150.0, 200.0] {
        b = b.frame_spike(at, 300.0).procs_at(at, vec![
            ProcUsage { name: "who-lagged.exe".into(), cpu_pct: 30.0, disk_mb_s: 0.0, gpu_pct: 0.0 },
            ProcUsage { name: "PresentMon-2.6.1-x64.exe".into(), cpu_pct: 30.0, disk_mb_s: 0.0, gpu_pct: 0.0 },
        ]);
    }
    let a = analyze(&b.build(), &th());
    assert!(a.events.iter().all(|e| e.culprits[0].culprit != Culprit::BackgroundApp));
}
