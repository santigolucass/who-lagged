use wl_core::analysis::analyze;
use wl_core::analysis::rules::{Culprit, Evidence};
use wl_core::analysis::verdict::Finding;
use wl_core::format::{read_session, FormatError};
use wl_core::model::ProcUsage;
use wl_core::synth::SessionBuilder;
use wl_core::thresholds::Thresholds;

fn ai(gpu: f32) -> Vec<ProcUsage> {
    vec![ProcUsage { name: "comfyui.exe".into(), cpu_pct: 3.0, disk_mb_s: 0.0, gpu_pct: gpu }]
}

#[test]
fn constant_ai_generator_is_named() {
    let mut b = SessionBuilder::new("TestGame.exe", 600.0, 60.0).sample_between(0.0, 600.0, |s| {
        if let Some(g) = s.gpu.as_mut() {
            g.util_pct = 99;
        }
    });
    for t in (0..600).step_by(5) {
        b = b.procs_at(t as f64, ai(80.0));
    }
    for t in [100.0, 200.0, 300.0, 400.0, 500.0] {
        b = b.frame_spike(t, 120.0).fps_between(t + 20.0, t + 30.0, 25.0);
    }
    let a = analyze(&b.build(), &Thresholds::default());
    assert!(
        a.findings.iter().any(|f| matches!(f, Finding::BackgroundGpu { name, avg_pct } if name == "comfyui.exe" && *avg_pct > 70.0)),
        "{:?}",
        a.findings
    );
    assert_eq!(a.verdict.top, Some(Culprit::BackgroundApp), "{:?}", a.verdict);
}

#[test]
fn gpu_spike_blames_background_app() {
    let s = SessionBuilder::new("TestGame.exe", 300.0, 60.0)
        .procs_at(140.0, ai(0.0))
        .procs_at(145.0, ai(0.0))
        .procs_at(150.0, ai(60.0))
        .frame_spike(150.0, 150.0)
        .build();
    let a = analyze(&s, &Thresholds::default());
    let e = a.events.iter().find(|e| (e.start_ms - 150_000.0).abs() < 1000.0).expect("stutter at 150 s");
    assert_eq!(e.culprits[0].culprit, Culprit::BackgroundApp);
    assert!(e.culprits[0]
        .evidence
        .iter()
        .any(|ev| matches!(ev, Evidence::BackgroundProc { gpu_pct, .. } if *gpu_pct == 60.0)));
}

#[test]
fn v1_file_rejected() {
    let mut bytes = b"WLAG".to_vec();
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    assert!(matches!(read_session(&bytes[..]), Err(FormatError::UnsupportedVersion(1))));
}

#[test]
fn compositor_is_never_the_background_gpu_app() {
    let mut b = SessionBuilder::new("TestGame.exe", 300.0, 60.0);
    for t in (0..300).step_by(5) {
        b = b.procs_at(t as f64, vec![ProcUsage { name: "dwm.exe".into(), cpu_pct: 2.0, disk_mb_s: 0.0, gpu_pct: 40.0 }]);
    }
    let a = analyze(&b.build(), &Thresholds::default());
    assert!(!a.findings.iter().any(|f| matches!(f, Finding::BackgroundGpu { .. })), "{:?}", a.findings);
}
