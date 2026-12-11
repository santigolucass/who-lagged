//! Platform-neutral analysis: detection, culprit scoring, verdict.
pub mod frames;
pub mod rules;
pub mod window;

use crate::model::CrashKind;
use rules::CulpritScore;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub duration_s: f64,
    pub recorded_s: f64,
    pub avg_fps: f32,
    pub p1_low_fps: f32,
    pub median_frame_ms: f32,
    pub frame_count: u64,
    pub insufficient: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    Stutter,
    LowFps,
    Crash(CrashKind),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: u32,
    pub kind: EventKind,
    pub start_ms: f64,
    pub end_ms: f64,
    pub lost_ms: f32,
    pub worst_frame_ms: f32,
    pub min_fps: Option<f32>,
    pub culprits: Vec<CulpritScore>,
}
