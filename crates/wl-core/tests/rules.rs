use wl_core::analysis::frames::{analysis_ranges, valid_frames};
use wl_core::analysis::rules::{Culprit, CulpritScore, Evidence};
use wl_core::analysis::window::{baseline, score_event, window_for, TelemetryIndex};
use wl_core::analysis::{Event, EventKind};
use wl_core::format::Session;
use wl_core::model::*;
use wl_core::synth::SessionBuilder;
use wl_core::thresholds::Thresholds;

fn ev(kind: EventKind) -> Event {
    Event { id: 1, kind, start_ms: 149_700.0, end_ms: 150_000.0, lost_ms: 280.0, worst_frame_ms: 300.0, min_fps: None, culprits: vec![] }
}

fn score_kind(s: &Session, kind: EventKind) -> Vec<CulpritScore> {
    let th = Thresholds::default();
    let frames = valid_frames(s);
    let r = analysis_ranges(s, &frames, &th);
    let base = baseline(s, &r);
    let e = ev(kind);
    let idx = TelemetryIndex::new(s);
    let w = window_for(&idx, &e, &th);
    score_event(&e, &w, &base, &s.header, &th)
}

fn score(s: &Session) -> Vec<CulpritScore> {
    score_kind(s, EventKind::Stutter)
}

fn b() -> SessionBuilder {
    SessionBuilder::new("Test Game", 300.0, 60.0).frame_spike(150.0, 300.0)
}

fn top(v: &[CulpritScore]) -> (Culprit, f32) {
    let c = v.first().expect("some culprit");
    (c.culprit, c.score)
}

fn gpu(f: impl Fn(&mut GpuSample) + 'static) -> impl Fn(&mut Sample) + 'static {
    move |s| f(s.gpu.as_mut().unwrap())
}

#[test]
fn healthy_spike_scores_nothing() {
    let v = score(&b().build());
    assert!(v.iter().all(|c| c.score < 0.4), "{v:?}");
}

#[test]
fn gpu_thermal_flag() {
    let s = b().sample_between(147.0, 151.0, gpu(|g| { g.throttle = ThrottleFlags(ThrottleFlags::HW_THERMAL); g.temp_c = 88; g.core_mhz = 1400; })).build();
    let v = score(&s);
    assert_eq!(top(&v), (Culprit::GpuThermal, 0.9));
    assert!(v[0].evidence.contains(&Evidence::ThermalThrottleFlag));
    assert!(v[0].evidence.contains(&Evidence::GpuTemp { c: 88 }));
}

#[test]
fn gpu_thermal_without_flag() {
    let s = b().sample_between(147.0, 151.0, gpu(|g| { g.temp_c = 85; g.core_mhz = 1500; })).build();
    assert_eq!(top(&score(&s)), (Culprit::GpuThermal, 0.5));
}

#[test]
fn gpu_power_limit() {
    let s = b().sample_between(147.0, 151.0, gpu(|g| { g.throttle = ThrottleFlags(ThrottleFlags::SW_POWER_CAP); g.power_w = 245.0; })).build();
    assert_eq!(top(&score(&s)), (Culprit::GpuPowerLimit, 0.8));
    let s = b().sample_between(147.0, 151.0, gpu(|g| g.power_w = 248.0)).build();
    assert_eq!(top(&score(&s)), (Culprit::GpuPowerLimit, 0.5));
}

#[test]
fn gpu_maxed_low_fps_only() {
    let s = b().sample_between(147.0, 151.0, gpu(|g| g.util_pct = 99)).build();
    assert_eq!(top(&score_kind(&s, EventKind::LowFps)), (Culprit::GpuMaxed, 0.7));
    assert!(score(&s).iter().all(|c| c.culprit != Culprit::GpuMaxed));
}

#[test]
fn vram_full() {
    let s = b()
        .sample_between(147.0, 148.5, gpu(|g| g.vram_used_mb = 11800))
        .sample_between(148.5, 151.0, gpu(|g| g.vram_used_mb = 12200))
        .build();
    assert_eq!(top(&score(&s)), (Culprit::VramFull, 0.8));
    let s = b().sample_between(147.0, 151.0, gpu(|g| g.vram_used_mb = 12000)).build();
    assert_eq!(top(&score(&s)), (Culprit::VramFull, 0.6));
}

#[test]
fn ram_full() {
    let s = b().sample_between(147.0, 151.0, |s| { s.ram_avail_mb = 900; s.hard_faults_per_s = 400.0; }).build();
    assert_eq!(top(&score(&s)), (Culprit::RamFull, 0.85));
    let s = b().sample_between(147.0, 151.0, |s| s.ram_avail_mb = 900).build();
    assert_eq!(top(&score(&s)), (Culprit::RamFull, 0.5));
}

/// Lucas's PC (62 GB, ~40 GB free): Windows Update made Windows read pages from disk at up to
/// 3600/s. With that much RAM free it's file reading, not memory running out.
#[test]
fn hard_faults_with_plenty_of_free_ram_are_not_ram_full() {
    let s = b().sample_between(147.0, 151.0, |s| s.hard_faults_per_s = 3589.0).build();
    assert!(!score(&s).iter().any(|c| c.culprit == Culprit::RamFull), "{:?}", score(&s));
}

#[test]
fn disk_bottleneck_hdd_bonus() {
    let s = b().sample_between(147.0, 151.0, |s| s.disk_active_pct = 98.0).build();
    assert_eq!(top(&score(&s)), (Culprit::DiskBottleneck, 0.75));
    let s = b()
        .header_mut(|h| h.specs.game_drive = DriveKind::Hdd)
        .sample_between(147.0, 151.0, |s| s.disk_queue = 3.0)
        .build();
    let (c, sc) = top(&score(&s));
    assert_eq!(c, Culprit::DiskBottleneck);
    assert!((sc - 0.85).abs() < 1e-6);
}

#[test]
fn cpu_bottleneck() {
    let s = b().sample_between(147.0, 151.0, |s| { s.cpu_max_core_pct = 99.0; s.gpu.as_mut().unwrap().util_pct = 55; }).build();
    assert_eq!(top(&score(&s)), (Culprit::CpuBottleneck, 0.75));
}

#[test]
fn cpu_throttling() {
    let s = b().sample_between(147.0, 151.0, |s| { s.cpu_perf_pct = 70.0; s.cpu_total_pct = 60.0; }).build();
    assert_eq!(top(&score(&s)), (Culprit::CpuThrottling, 0.7));
}

#[test]
fn background_app_named() {
    let s = b()
        .procs_at(150.0, vec![ProcUsage { name: "chrome.exe".into(), cpu_pct: 40.0, disk_mb_s: 1.0, gpu_pct: 0.0 }])
        .build();
    let v = score(&s);
    assert_eq!(top(&v), (Culprit::BackgroundApp, 0.7));
    assert!(v[0].evidence.iter().any(|e| matches!(e, Evidence::BackgroundProc { name, .. } if name == "chrome.exe")));
}

#[test]
fn game_itself_is_not_a_background_app() {
    let s = b()
        .procs_at(150.0, vec![ProcUsage { name: "TestGame.exe".into(), cpu_pct: 60.0, disk_mb_s: 0.0, gpu_pct: 0.0 }])
        .build();
    assert!(score(&s).iter().all(|c| c.culprit != Culprit::BackgroundApp));
}

#[test]
fn steady_background_app_is_not_blamed() {
    let busy = || vec![ProcUsage { name: "obs64.exe".into(), cpu_pct: 20.0, disk_mb_s: 0.0, gpu_pct: 0.0 }];
    let s = b().procs_at(140.0, busy()).procs_at(145.0, busy()).procs_at(150.0, busy()).procs_at(155.0, busy()).build();
    assert!(score(&s).iter().all(|c| c.culprit != Culprit::BackgroundApp));
}

#[test]
fn driver_reset_marker() {
    let s = b().marker(150.2, MarkerKind::Crash(CrashKind::DriverReset)).build();
    let v = score(&s);
    assert_eq!(top(&v), (Culprit::DriverOrHardware, 0.95));
    assert!(v[0].evidence.contains(&Evidence::DriverReset));
}

#[test]
fn no_gpu_skips_gpu_rules() {
    let s = b().no_gpu().sample_between(147.0, 151.0, |s| s.cpu_max_core_pct = 99.0).build();
    let v = score(&s);
    assert!(v.iter().all(|c| !matches!(c.culprit, Culprit::GpuThermal | Culprit::GpuPowerLimit | Culprit::GpuMaxed | Culprit::VramFull)));
    assert_eq!(top(&v), (Culprit::CpuBottleneck, 0.5));
}

#[test]
fn results_sorted_desc() {
    let s = b().sample_between(147.0, 151.0, |s| { s.disk_active_pct = 95.0; s.gpu.as_mut().unwrap().throttle = ThrottleFlags(ThrottleFlags::SW_THERMAL); }).build();
    let v = score(&s);
    assert!(v.windows(2).all(|w| w[0].score >= w[1].score));
    assert_eq!(v[0].culprit, Culprit::GpuThermal);
}

/// Lucas's session: python.exe (AI generation) wrote ~1 GB/s while the game drive was busy.
/// The busy disk was that app's doing, so the app is the culprit, named with its disk use.
#[test]
fn busy_disk_with_heavy_background_writer_blames_the_app() {
    let heavy = |mb: f32| vec![wl_core::model::ProcUsage { name: "python.exe".into(), cpu_pct: 6.0, disk_mb_s: mb, gpu_pct: 30.0 }];
    let s = b()
        .procs_at(145.0, heavy(900.0))
        .procs_at(150.0, heavy(900.0))
        .sample_between(147.0, 151.0, |s| s.disk_queue = 13.0)
        .build();
    let c = score(&s);
    assert_eq!(c[0].culprit, Culprit::BackgroundApp, "{c:?}");
    assert!(c[0].evidence.iter().any(|e| matches!(e, wl_core::analysis::rules::Evidence::BackgroundProc { name, disk_mb_s, .. } if name == "python.exe" && *disk_mb_s >= 900.0)), "{c:?}");
}
