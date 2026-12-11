//! Streams one game session to a writer: frames every tick, telemetry every 1 s,
//! process snapshots every 5 s, flush at most every 5 s.
use std::io::{self, Write};
use wl_collect::{CollectError, FrameSource, ProcessSource, TelemetrySource};
use wl_core::format::SessionWriter;
use wl_core::model::{FrameRec, Marker, MarkerKind, Record, SessionHeader};

const SAMPLE_MS: f64 = 1000.0;
const PROCS_MS: f64 = 5000.0;
const FLUSH_MS: f64 = 5000.0;

pub struct Sources {
    pub frames: Box<dyn FrameSource>,
    pub telemetry: Box<dyn TelemetrySource>,
    pub procs: Box<dyn ProcessSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecState {
    Recording,
    Paused,
}

pub struct Recorder<W: Write> {
    out: SessionWriter<W>,
    src: Sources,
    state: RecState,
    frame_error: Option<String>,
    buf: Vec<FrameRec>,
    last_sample: Option<f64>,
    last_procs: Option<f64>,
    last_flush: f64,
}

impl<W: Write> Recorder<W> {
    pub fn start(w: W, header: &SessionHeader, src: Sources) -> io::Result<Self> {
        Ok(Recorder {
            out: SessionWriter::new(w, header)?,
            src,
            state: RecState::Recording,
            frame_error: None,
            buf: Vec::with_capacity(512),
            last_sample: None,
            last_procs: None,
            last_flush: 0.0,
        })
    }

    pub fn state(&self) -> RecState {
        self.state
    }

    /// Why frames stopped arriving, if they did.
    pub fn frame_error(&self) -> Option<&str> {
        self.frame_error.as_deref()
    }

    pub fn tick(&mut self, now_ms: f64) -> io::Result<()> {
        self.drain_frames()?;
        if self.state == RecState::Recording {
            if self.last_sample.is_none_or(|t| now_ms - t >= SAMPLE_MS) {
                self.last_sample = Some(now_ms);
                let s = self.src.telemetry.sample(now_ms);
                self.out.write(&Record::Sample(s))?;
            }
            if self.last_procs.is_none_or(|t| now_ms - t >= PROCS_MS) {
                self.last_procs = Some(now_ms);
                let p = self.src.procs.snapshot(now_ms);
                self.out.write(&Record::Procs(p))?;
                if let Some(v) = self.src.procs.vram(now_ms) {
                    self.out.write(&Record::Vram(v))?;
                }
            }
        }
        if now_ms - self.last_flush >= FLUSH_MS {
            self.last_flush = now_ms;
            self.out.flush()?;
        }
        Ok(())
    }

    fn drain_frames(&mut self) -> io::Result<()> {
        if self.frame_error.is_some() {
            return Ok(());
        }
        self.buf.clear();
        if let Err(e) = self.src.frames.drain(&mut self.buf) {
            self.frame_error = Some(match e {
                CollectError::Stopped(s) => s,
                CollectError::Io(e) => e.to_string(),
            });
        }
        if self.state == RecState::Recording {
            for f in &self.buf {
                self.out.write(&Record::Frame(*f))?;
            }
        }
        Ok(())
    }

    pub fn pause(&mut self, now_ms: f64) {
        if self.state == RecState::Recording {
            let _ = self.drain_frames();
            self.state = RecState::Paused;
            let _ = self.out.write(&Record::Marker(Marker { t_ms: now_ms, kind: MarkerKind::Paused }));
        }
    }

    pub fn resume(&mut self, now_ms: f64) {
        if self.state == RecState::Paused {
            let _ = self.drain_frames(); // discard what arrived while paused
            self.state = RecState::Recording;
            // Fresh baselines: rates in the next readings cover time after the resume only.
            self.src.telemetry.restart(now_ms);
            self.src.procs.restart(now_ms);
            self.last_sample = Some(now_ms);
            self.last_procs = Some(now_ms);
            let _ = self.out.write(&Record::Marker(Marker { t_ms: now_ms, kind: MarkerKind::Resumed }));
        }
    }

    /// Writes extra records (e.g. crash markers found after exit) before `finish`.
    pub fn write_marker(&mut self, m: Marker) -> io::Result<()> {
        self.out.write(&Record::Marker(m))
    }

    pub fn finish(self, now_ms: f64, exit_code: Option<i32>) -> io::Result<W> {
        self.finish_with(now_ms, exit_code, false)
    }

    /// Like `finish`, but kills the frame source instead of waiting for it (Windows shutdown).
    pub fn finish_now(self, now_ms: f64) -> io::Result<W> {
        self.finish_with(now_ms, None, true)
    }

    fn finish_with(mut self, now_ms: f64, exit_code: Option<i32>, kill: bool) -> io::Result<W> {
        self.drain_frames()?;
        if kill {
            self.src.frames.kill();
        } else {
            self.src.frames.stop();
        }
        self.out.write(&Record::Marker(Marker { t_ms: now_ms, kind: MarkerKind::GameExited { exit_code } }))?;
        self.out.flush()?;
        self.out.into_inner()
    }
}
