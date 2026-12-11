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

/// PresentMon 2.6.1 console flags: one process, CSV on stdout, exit with the game.
pub fn presentmon_args(pid: u32) -> Vec<String> {
    [
        "--process_id", &pid.to_string(), "--output_stdout", "--terminate_on_proc_exit", "--no_console_stats",
        "--stop_existing_session", "--session_name", "WhoLagged",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Hidden, below-normal-priority PresentMon for the game `pid`.
#[cfg(windows)]
pub fn presentmon_command(exe: &std::path::Path, pid: u32) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
    let mut c = std::process::Command::new(exe);
    c.args(presentmon_args(pid)).creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    c
}

const BATCH: usize = 256;
const BATCH_MS: u128 = 250;

/// Runs PresentMon (or any command printing its CSV) and streams frames from a reader thread.
pub struct PresentMonSource {
    child: std::process::Child,
    rx: std::sync::mpsc::Receiver<Vec<FrameRec>>,
    reader: Option<std::thread::JoinHandle<()>>,
}

impl PresentMonSource {
    /// `offset_ms`: session-clock time at spawn; PresentMon's `TimeInMs` counts from its own start.
    pub fn spawn(mut cmd: std::process::Command, offset_ms: f64) -> std::io::Result<Self> {
        use std::io::BufRead;
        use std::process::Stdio;
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = std::thread::Builder::new().name("presentmon-reader".into()).spawn(move || {
            let mut r = std::io::BufReader::with_capacity(16 * 1024, stdout);
            let mut line = String::new();
            let mut map: Option<ColumnMap> = None;
            let mut batch = Vec::with_capacity(BATCH);
            let mut last_send = std::time::Instant::now();
            while matches!(r.read_line(&mut line), Ok(n) if n > 0) {
                match &map {
                    None => map = parse_header(&line),
                    Some(m) => {
                        if let Some(f) = parse_row(m, &line, offset_ms) {
                            batch.push(f);
                        }
                    }
                }
                line.clear();
                if batch.len() >= BATCH || (!batch.is_empty() && last_send.elapsed().as_millis() >= BATCH_MS) {
                    if tx.send(std::mem::replace(&mut batch, Vec::with_capacity(BATCH))).is_err() {
                        return;
                    }
                    last_send = std::time::Instant::now();
                }
            }
            if !batch.is_empty() {
                let _ = tx.send(batch);
            }
        })?;
        Ok(PresentMonSource { child, rx, reader: Some(reader) })
    }
}

/// How long `stop` waits for PresentMon to exit by itself before killing it.
pub const STOP_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

impl PresentMonSource {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Waits up to `grace` for the process to exit, then kills it. Returns true if it was killed.
    pub fn stop_graceful(&mut self, grace: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + grace;
        let mut killed = false;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(50))
                }
                _ => {
                    killed = self.child.kill().is_ok();
                    let _ = self.child.wait();
                    break;
                }
            }
        }
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
        killed
    }
}

impl crate::FrameSource for PresentMonSource {
    fn drain(&mut self, out: &mut Vec<FrameRec>) -> Result<(), crate::CollectError> {
        use std::sync::mpsc::TryRecvError;
        loop {
            match self.rx.try_recv() {
                Ok(v) => out.extend(v),
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    let code = self.child.try_wait().ok().flatten().and_then(|s| s.code());
                    return Err(crate::CollectError::Stopped(format!("PresentMon exited (code {code:?})")));
                }
            }
        }
    }

    /// Lets PresentMon end by itself (it exits when the game does, closing its trace session);
    /// kills it after `STOP_GRACE`. Killing can leave the trace session running, so callers also
    /// stop it by name (`win::etw::stop_session`).
    fn stop(&mut self) {
        self.stop_graceful(STOP_GRACE);
    }
}

impl Drop for PresentMonSource {
    fn drop(&mut self) {
        crate::FrameSource::stop(self);
    }
}
