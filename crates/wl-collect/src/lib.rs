//! Data collectors for Who Lagged?. Pure parts build everywhere; OS collectors live in `win`.
use wl_core::model::{CrashKind, FrameRec, ProcSnapshot, Sample};

pub mod crash;
pub mod presentmon;
pub mod procs;
#[cfg(windows)]
pub mod win;
#[cfg(feature = "fake")]
pub mod fake;

#[derive(Debug)]
pub enum CollectError {
    /// The source ended (e.g. PresentMon exited); carries a short reason.
    Stopped(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for CollectError {
    fn from(e: std::io::Error) -> Self {
        CollectError::Io(e)
    }
}

/// Per-frame timings of the game. Frame `t_ms` is already on the session clock.
pub trait FrameSource {
    fn drain(&mut self, out: &mut Vec<FrameRec>) -> Result<(), CollectError>;
    fn stop(&mut self);
    /// Stops at once, with no grace period (Windows is shutting down).
    fn kill(&mut self) {
        self.stop()
    }
}

/// One hardware sample. Never fails: missing values are 0 or None.
pub trait TelemetrySource {
    fn sample(&mut self, t_ms: f64) -> Sample;
    /// Takes a fresh baseline for rate counters (after a pause), so the next sample's rates
    /// cover only the time since `t_ms`.
    fn restart(&mut self, _t_ms: f64) {}
}

/// Busiest non-game processes.
pub trait ProcessSource {
    fn snapshot(&mut self, t_ms: f64) -> ProcSnapshot;
    /// Like `TelemetrySource::restart`: the next snapshot's rates start at `t_ms`.
    fn restart(&mut self, _t_ms: f64) {}
    /// Which apps hold dedicated video memory; None when unavailable.
    fn vram(&mut self, _t_ms: f64) -> Option<wl_core::model::VramSnapshot> {
        None
    }
}

/// Crash-related system events, as (unix ms, kind).
pub trait CrashSource {
    fn crashes_between(&mut self, game_exe: &str, from_unix_ms: i64, to_unix_ms: i64) -> Vec<(i64, CrashKind)>;
}
