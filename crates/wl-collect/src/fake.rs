//! Scriptable sources for tests.
use crate::{CollectError, CrashSource, FrameSource, ProcessSource, TelemetrySource};
use std::collections::VecDeque;
use wl_core::model::{CrashKind, FrameRec, ProcSnapshot, Sample};

/// Each `drain` pops one batch; when empty, drains nothing.
#[derive(Default)]
pub struct FakeFrames {
    pub batches: VecDeque<Result<Vec<FrameRec>, CollectError>>,
    pub stopped: bool,
}

impl FrameSource for FakeFrames {
    fn drain(&mut self, out: &mut Vec<FrameRec>) -> Result<(), CollectError> {
        match self.batches.pop_front() {
            Some(Ok(v)) => {
                out.extend(v);
                Ok(())
            }
            Some(Err(e)) => Err(e),
            None => Ok(()),
        }
    }
    fn stop(&mut self) {
        self.stopped = true;
    }
}

pub struct FakeTelemetry {
    pub gpu: bool,
}

impl TelemetrySource for FakeTelemetry {
    fn sample(&mut self, t_ms: f64) -> Sample {
        let mut s = wl_core::synth::default_sample(t_ms);
        if !self.gpu {
            s.gpu = None;
        }
        s
    }
}

#[derive(Default)]
pub struct FakeProcs;

impl ProcessSource for FakeProcs {
    fn snapshot(&mut self, t_ms: f64) -> ProcSnapshot {
        ProcSnapshot { t_ms, top: Vec::new() }
    }
}

/// No process usage, fixed video-memory holders.
pub struct FakeVramProcs(pub Vec<wl_core::model::VramUse>);

impl ProcessSource for FakeVramProcs {
    fn snapshot(&mut self, t_ms: f64) -> ProcSnapshot {
        ProcSnapshot { t_ms, top: Vec::new() }
    }
    fn vram(&mut self, t_ms: f64) -> Option<wl_core::model::VramSnapshot> {
        Some(wl_core::model::VramSnapshot { t_ms, top: self.0.clone() })
    }
}

pub struct FakeCrashes(pub Vec<(i64, CrashKind)>);

impl CrashSource for FakeCrashes {
    fn crashes_between(&mut self, _game_exe: &str, from: i64, to: i64) -> Vec<(i64, CrashKind)> {
        self.0.iter().filter(|(t, _)| *t >= from && *t <= to).cloned().collect()
    }
}
