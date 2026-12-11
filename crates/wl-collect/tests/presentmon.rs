use wl_collect::presentmon::{parse_header, parse_row};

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
    let frames: Vec<_> = lines.filter_map(|l| parse_row(&map, l, 1000.0)).collect();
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
    assert!(parse_row(&map, &na.join(","), 0.0).is_none());
    assert!(parse_row(&map, "Overwatch.exe,1,2", 0.0).is_none());
    assert!(parse_row(&map, "", 0.0).is_none());
}

#[test]
fn missing_required_column_rejects_header() {
    assert!(parse_header("Application,ProcessID,TimeInMs,MsGPUBusy").is_none());
}
