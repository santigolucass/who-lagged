//! PresentMon 2.x CSV → frames.
use wl_core::model::FrameRec;

/// Column positions in PresentMon's CSV header.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnMap {
    pub time: usize,
    pub between_presents: usize,
    pub between_display: Option<usize>,
    pub gpu_busy: Option<usize>,
    pub pid: Option<usize>,
}

/// Reads the header line. Needs `TimeInMs` and `MsBetweenPresents`.
pub fn parse_header(line: &str) -> Option<ColumnMap> {
    let line = line.trim_start_matches('\u{feff}').trim_end();
    let find = |name: &str| line.split(',').position(|c| c.trim() == name);
    Some(ColumnMap {
        time: find("TimeInMs")?,
        between_presents: find("MsBetweenPresents")?,
        between_display: find("MsBetweenDisplayChange"),
        gpu_busy: find("MsGPUBusy"),
        pid: find("ProcessID"),
    })
}

fn num(s: &str) -> Option<f64> {
    let v: f64 = s.trim().parse().ok()?;
    v.is_finite().then_some(v)
}

/// One CSV row → a frame on the session clock (`offset_ms` + PresentMon's `TimeInMs`).
pub fn parse_row(map: &ColumnMap, line: &str, offset_ms: f64) -> Option<FrameRec> {
    let cols: Vec<&str> = line.trim_end().split(',').collect();
    let t = num(cols.get(map.time)?)?;
    let frame = num(cols.get(map.between_presents)?)?;
    if frame <= 0.0 || t < 0.0 {
        return None;
    }
    let gpu_busy_ms = map.gpu_busy.and_then(|i| cols.get(i)).and_then(|s| num(s)).map(|v| v as f32);
    let displayed = map
        .between_display
        .and_then(|i| cols.get(i))
        .map(|s| s.trim() != "NA")
        .unwrap_or(true);
    Some(FrameRec { t_ms: offset_ms + t, frame_ms: frame as f32, gpu_busy_ms, displayed })
}
