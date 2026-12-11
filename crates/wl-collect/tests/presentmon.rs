use wl_collect::presentmon::{parse_header, parse_row, Clock};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/presentmon/overwatch-2.6.1-excerpt.csv");

fn fixture() -> String {
    std::fs::read_to_string(FIXTURE).unwrap()
}

#[test]
fn header_with_bom_is_parsed() {
    let f = fixture();
    let map = parse_header(f.lines().next().unwrap()).expect("header");
    assert!(map.between_display.is_some());
    assert!(map.gpu_busy.is_some());
}

#[test]
fn fixture_parses_to_frames() {
    let f = fixture();
    let mut lines = f.lines();
    let map = parse_header(lines.next().unwrap()).unwrap();
    let frames: Vec<_> = lines.filter_map(|l| parse_row(&map, l, Clock::since_spawn(1000.0))).collect();
    assert!(frames.len() >= 1990, "{}", frames.len());
    assert!((frames[0].t_ms - 1017.3471).abs() < 0.001, "{}", frames[0].t_ms);
    let mean = frames.iter().map(|f| f.frame_ms as f64).sum::<f64>() / frames.len() as f64;
    let fps = 1000.0 / mean;
    assert!((60.0..=240.0).contains(&fps), "{fps}");
    assert!(frames.windows(2).all(|w| w[0].t_ms <= w[1].t_ms));
}

#[test]
fn na_and_garbage_rows_are_skipped() {
    let f = fixture();
    let mut lines = f.lines();
    let map = parse_header(lines.next().unwrap()).unwrap();
    let good = lines.next().unwrap();
    let cols: Vec<&str> = good.split(',').collect();
    let mut na = cols.clone();
    na[10] = "NA";
    assert!(parse_row(&map, &na.join(","), Clock::since_spawn(0.0)).is_none());
    assert!(parse_row(&map, "Overwatch.exe,1,2", Clock::since_spawn(0.0)).is_none());
    assert!(parse_row(&map, "", Clock::since_spawn(0.0)).is_none());
}

#[test]
fn missing_required_column_rejects_header() {
    assert!(parse_header("Application,ProcessID,TimeInMs,MsGPUBusy").is_none());
}

/// With `--qpc_time` PresentMon stamps frames with raw performance-counter ticks, so frames land
/// on the session clock exactly instead of relative to PresentMon's own (later) start.
#[test]
fn qpc_time_maps_onto_the_session_clock() {
    use wl_collect::presentmon::Clock;
    let header = "Application,ProcessID,SwapChainAddress,TimeInQPC,MsBetweenSimulationStart,MsBetweenPresents,MsBetweenDisplayChange";
    let map = parse_header(header).expect("TimeInQPC header");
    // 10 MHz counter: 10_000 ticks per ms; session started at tick 1_000_000_000.
    let clock = Clock { spawn_ms: 50.0, qpc: Some((1_000_000_000, 10_000.0)) };
    let f = parse_row(&map, "Game.exe,1,0x1,1000123450,NA,16.5,16.6", clock).unwrap();
    assert!((f.t_ms - 12.345).abs() < 1e-9, "{}", f.t_ms);
    assert_eq!(f.frame_ms, 16.5);
    // A frame stamped before the session started is dropped.
    assert!(parse_row(&map, "Game.exe,1,0x1,999999999,NA,16.5,16.6", clock).is_none());
    // Without a counter origin, QPC stamps can't be placed.
    assert!(parse_row(&map, "Game.exe,1,0x1,1000123450,NA,16.5,16.6", Clock::since_spawn(50.0)).is_none());
}

#[test]
fn presentmon_is_asked_for_qpc_time() {
    assert!(wl_collect::presentmon::presentmon_args(7).iter().any(|a| a == "--qpc_time"));
}
