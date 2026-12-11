//! From Lucas's first real Overwatch session: the game stopped presenting frames ~17 s before it
//! exited (minimized or closing) while an AI generator kept the GPU at its power limit. That tail was
//! reported as an 18 s "FPS drop" caused by the power limit and became the headline verdict.
use wl_core::analysis::analyze;
use wl_core::analysis::verdict::Finding;
use wl_core::analysis::EventKind;
use wl_core::format::Session;
use wl_core::model::{MarkerKind, ProcUsage, Record};
use wl_core::synth::SessionBuilder;
use wl_core::thresholds::Thresholds;

fn drop_frames(mut s: Session, from_s: f64, to_s: f64) -> Session {
    s.records.retain(|r| !matches!(r, Record::Frame(f) if f.t_ms >= from_s * 1000.0 && f.t_ms < to_s * 1000.0));
    s
}

#[test]
fn no_frames_before_exit_is_not_an_fps_drop() {
    let s = SessionBuilder::new("Overwatch.exe", 324.0, 110.0)
        .sample_between(305.0, 324.0, |x| {
            if let Some(g) = x.gpu.as_mut() {
                g.power_w = g.power_limit_w + 1.0;
            }
        })
        .marker(324.0, MarkerKind::GameExited { exit_code: Some(0) })
        .build();
    let s = drop_frames(s, 307.0, 400.0);
    let a = analyze(&s, &Thresholds::default());
    assert!(!a.events.iter().any(|e| e.kind == EventKind::LowFps), "{:?}", a.events);
}

#[test]
fn alt_tab_gap_is_not_a_stutter() {
    let s = SessionBuilder::new("Overwatch.exe", 300.0, 110.0).build();
    // Game minimized for 20 s: no presents, then the first frame back reports a 20 s frame time.
    let mut s = drop_frames(s, 120.0, 140.0);
    for r in s.records.iter_mut() {
        if let Record::Frame(f) = r {
            if f.t_ms >= 140_000.0 {
                f.frame_ms = (f.t_ms - 120_000.0) as f32;
                break;
            }
        }
    }
    let a = analyze(&s, &Thresholds::default());
    assert!(!a.events.iter().any(|e| e.start_ms > 115_000.0 && e.start_ms < 145_000.0), "{:?}", a.events);
}

#[test]
fn short_hang_is_still_a_stutter() {
    let s = SessionBuilder::new("Overwatch.exe", 300.0, 110.0).frame_spike(150.0, 1500.0).build();
    let a = analyze(&s, &Thresholds::default());
    assert!(a.events.iter().any(|e| e.kind == EventKind::Stutter && (e.start_ms - 150_000.0).abs() < 3000.0), "{:?}", a.events);
}

#[test]
fn two_processes_with_one_name_are_added_up() {
    let mut b = SessionBuilder::new("Overwatch.exe", 300.0, 110.0);
    for t in (0..300).step_by(5) {
        b = b.procs_at(
            t as f64,
            vec![
                ProcUsage { name: "python.exe".into(), cpu_pct: 6.0, disk_mb_s: 0.0, gpu_pct: 31.0 },
                ProcUsage { name: "python.exe".into(), cpu_pct: 0.5, disk_mb_s: 0.0, gpu_pct: 0.0 },
            ],
        );
    }
    let a = analyze(&b.build(), &Thresholds::default());
    assert!(
        a.findings.iter().any(|f| matches!(f, Finding::BackgroundGpu { name, avg_pct } if name == "python.exe" && *avg_pct > 25.0)),
        "{:?}",
        a.findings
    );
}
