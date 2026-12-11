#![allow(dead_code)]
use wl_core::analysis::{analyze, Analysis};
use wl_core::format::Session;
use wl_core::model::*;
use wl_core::synth::SessionBuilder;
use wl_core::thresholds::Thresholds;

pub fn thermal_session() -> Session {
    let mut b = SessionBuilder::new("Cyberpunk 2077", 600.0, 60.0)
        .frame_spike(300.0, 180.0)
        .sample_between(298.0, 301.0, |s| s.disk_active_pct = 97.0);
    for i in 0..8 {
        let at = 60.0 + i as f64 * 30.0;
        b = b.frame_spike(at, 300.0).sample_between(at - 3.0, at + 1.0, |s| {
            let g = s.gpu.as_mut().unwrap();
            g.throttle = ThrottleFlags(ThrottleFlags::HW_THERMAL);
            g.temp_c = 87;
            g.core_mhz = 1500;
        });
    }
    b.build()
}

pub fn analyzed(s: &Session) -> Analysis {
    analyze(s, &Thresholds::default())
}
