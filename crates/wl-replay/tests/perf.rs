use std::time::Instant;
use wl_core::analysis::analyze;
use wl_core::synth::SessionBuilder;
use wl_core::text::Lang;
use wl_core::thresholds::Thresholds;

#[test]
#[ignore = "run with --release -- --ignored"]
fn analyze_one_hour_240fps_fast() {
    let mut b = SessionBuilder::new("Perf", 3600.0, 240.0);
    for i in 0..50 {
        b = b.frame_spike(60.0 + i as f64 * 70.0, 200.0);
    }
    let s = b.build();
    let t0 = Instant::now();
    let a = analyze(&s, &Thresholds::default());
    let _ = wl_report::render_html(&s, &a, Lang::En);
    let dt = t0.elapsed();
    assert_eq!(a.events.len(), 50);
    assert!(dt.as_secs_f64() < 2.0, "{dt:?}");
    eprintln!("analyze+render 1h@240fps: {dt:?}");
}
