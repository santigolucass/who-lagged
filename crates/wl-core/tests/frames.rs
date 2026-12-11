use wl_core::analysis::frames::{analysis_ranges, detect_low_fps, detect_stutters, frame_summary, valid_frames};
use wl_core::analysis::{Event, EventKind, Summary};
use wl_core::format::Session;
use wl_core::model::{MarkerKind, Record};
use wl_core::synth::SessionBuilder;
use wl_core::thresholds::Thresholds;

fn run(s: &Session) -> (Summary, Vec<Event>, Vec<Event>) {
    let th = Thresholds::default();
    let frames = valid_frames(s);
    let ranges = analysis_ranges(s, &frames, &th);
    let sum = frame_summary(&frames, &ranges, &th);
    let st = detect_stutters(&frames, &ranges, &sum, &th);
    let lo = detect_low_fps(&frames, &ranges, &sum, &st, &th);
    (sum, st, lo)
}

fn finite(s: &Summary) -> bool {
    [s.avg_fps, s.p1_low_fps, s.median_frame_ms].iter().all(|v| v.is_finite())
        && s.duration_s.is_finite()
        && s.recorded_s.is_finite()
}

#[test]
fn healthy_has_no_events() {
    let (sum, st, lo) = run(&SessionBuilder::new("G", 300.0, 60.0).build());
    assert!(!sum.insufficient);
    assert!(st.is_empty(), "{st:?}");
    assert!(lo.is_empty(), "{lo:?}");
    assert!((sum.avg_fps - 60.0).abs() < 1.0, "{}", sum.avg_fps);
    assert!((sum.median_frame_ms - 16.67).abs() < 0.6);
}

#[test]
fn single_spike_is_one_stutter() {
    let (_, st, lo) = run(&SessionBuilder::new("G", 300.0, 60.0).frame_spike(120.0, 250.0).build());
    assert_eq!(st.len(), 1, "{st:?}");
    let e = &st[0];
    assert!(matches!(e.kind, EventKind::Stutter));
    assert!(e.worst_frame_ms >= 250.0);
    assert!((e.lost_ms - 233.0).abs() < 5.0, "lost {}", e.lost_ms);
    assert!((e.end_ms - 120_000.0).abs() < 50.0);
    assert!(lo.is_empty());
}

#[test]
fn close_spikes_merge() {
    let (_, st, _) = run(&SessionBuilder::new("G", 300.0, 60.0).frame_spike(100.0, 250.0).frame_spike(100.3, 250.0).build());
    assert_eq!(st.len(), 1, "{st:?}");
    let (_, st, _) = run(&SessionBuilder::new("G", 300.0, 60.0).frame_spike(100.0, 250.0).frame_spike(101.0, 250.0).build());
    assert_eq!(st.len(), 2, "{st:?}");
}

#[test]
fn low_fps_period_detected() {
    let (_, st, lo) = run(&SessionBuilder::new("G", 300.0, 60.0).fps_between(200.0, 210.0, 30.0).build());
    assert!(st.is_empty(), "{st:?}");
    assert_eq!(lo.len(), 1, "{lo:?}");
    let e = &lo[0];
    assert!(matches!(e.kind, EventKind::LowFps));
    assert!((e.start_ms - 200_000.0).abs() <= 1000.0, "start {}", e.start_ms);
    assert!(e.min_fps.unwrap() < 35.0);
    assert!(e.lost_ms > 0.0);
}

#[test]
fn floor_applies() {
    // 29.7 fps is above 0.7 × 42 = 29.4, so only the 30 fps floor catches it.
    let (_, _, lo) = run(&SessionBuilder::new("G", 300.0, 42.0).fps_between(200.0, 207.0, 29.7).build());
    assert_eq!(lo.len(), 1, "{lo:?}");
}

#[test]
fn paused_range_ignored() {
    let s = SessionBuilder::new("G", 300.0, 60.0)
        .marker(100.0, MarkerKind::Paused)
        .frame_spike(105.0, 400.0)
        .fps_between(102.0, 108.0, 20.0)
        .marker(110.0, MarkerKind::Resumed)
        .build();
    let (sum, st, lo) = run(&s);
    assert!(st.is_empty(), "{st:?}");
    assert!(lo.is_empty(), "{lo:?}");
    assert!((sum.recorded_s - 290.0).abs() < 1.0, "{}", sum.recorded_s);
}

#[test]
fn insufficient_data() {
    let (sum, st, lo) = run(&SessionBuilder::new("G", 20.0, 60.0).frame_spike(15.0, 300.0).build());
    assert!(sum.insufficient);
    assert!(st.is_empty() && lo.is_empty());
    assert!(finite(&sum));

    let mut s = SessionBuilder::new("G", 120.0, 60.0).build();
    s.records.retain(|r| !matches!(r, Record::Frame(_)));
    let (sum, st, lo) = run(&s);
    assert!(sum.insufficient);
    assert_eq!(sum.frame_count, 0);
    assert!(st.is_empty() && lo.is_empty());
    assert!(finite(&sum), "{sum:?}");
}

#[test]
fn uncapped_and_hang() {
    let s = SessionBuilder::new("G", 300.0, 60.0)
        .fps_between(0.0, 60.0, 1200.0)
        .frame_spike(150.0, 4_000.0)
        .build();
    let (sum, st, lo) = run(&s);
    assert_eq!(st.len(), 1, "{st:?}");
    // Gaps of 5 s or more are "not drawing" (alt-tab, minimized); see not_drawing.rs.
    assert!(st[0].worst_frame_ms >= 4_000.0);
    assert!(lo.is_empty(), "hang must not also be a low-fps period: {lo:?}");
    assert!((1000.0 / sum.median_frame_ms - 60.0).abs() < 3.0, "time-weighted median {}", sum.median_frame_ms);
}

#[test]
fn zero_and_nan_frames_dropped() {
    let mut s = SessionBuilder::new("G", 120.0, 60.0).build();
    for (i, r) in s.records.iter_mut().enumerate() {
        if let Record::Frame(f) = r {
            if i % 97 == 0 {
                f.frame_ms = 0.0;
            } else if i % 89 == 0 {
                f.frame_ms = f32::NAN;
            }
        }
    }
    let (sum, st, lo) = run(&s);
    assert!(finite(&sum));
    assert!(st.is_empty() && lo.is_empty());
}
