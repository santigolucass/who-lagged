use wl_core::model::Record;
use wl_core::synth::SessionBuilder;

fn counts(s: &wl_core::format::Session) -> (usize, usize, usize) {
    let mut c = (0, 0, 0);
    for r in &s.records {
        match r {
            Record::Frame(_) => c.0 += 1,
            Record::Sample(_) => c.1 += 1,
            Record::Procs(_) => c.2 += 1,
            Record::Marker(_) | Record::Vram(_) => {}
        }
    }
    c
}

#[test]
fn healthy_session_shape() {
    let s = SessionBuilder::new("Test Game", 60.0, 100.0).build();
    let (f, smp, p) = counts(&s);
    assert!((5995..=6005).contains(&f), "frames {f}");
    assert_eq!(smp, 60);
    assert_eq!(p, 12);
    assert_eq!(s.header.game.display_name, "Test Game");
}

#[test]
fn spike_present() {
    let s = SessionBuilder::new("G", 60.0, 100.0).frame_spike(30.0, 250.0).build();
    let spike = s.records.iter().find_map(|r| match r {
        Record::Frame(f) if f.frame_ms >= 200.0 => Some(*f),
        _ => None,
    });
    let spike = spike.expect("spike frame");
    assert!((spike.t_ms - 30_000.0).abs() < 50.0, "at {}", spike.t_ms);
}

#[test]
fn sample_override_applies() {
    let s = SessionBuilder::new("G", 60.0, 100.0)
        .sample_between(20.0, 25.0, |smp| smp.gpu.as_mut().unwrap().temp_c = 87)
        .build();
    for r in &s.records {
        if let Record::Sample(smp) = r {
            let hot = smp.gpu.as_ref().unwrap().temp_c == 87;
            let inside = smp.t_ms >= 20_000.0 && smp.t_ms <= 25_000.0;
            assert_eq!(hot, inside, "t={}", smp.t_ms);
        }
    }
}

#[test]
fn records_sorted_by_time() {
    let s = SessionBuilder::new("G", 30.0, 60.0).frame_spike(10.0, 300.0).build();
    let ts: Vec<f64> = s.records.iter().map(wl_core::synth::record_time).collect();
    assert!(ts.windows(2).all(|w| w[0] <= w[1]));
}
