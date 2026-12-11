//! Every tunable number used by the analysis, in one place (spec §8.5).

#[derive(Debug, Clone, PartialEq)]
pub struct Thresholds {
    pub warmup_s: f64,
    pub stutter_ratio: f32,
    pub stutter_abs_ms: f32,
    pub stutter_window_s: f64,
    pub stutter_merge_s: f64,
    pub lowfps_window_s: f64,
    pub lowfps_ratio: f32,
    pub lowfps_floor_fps: f32,
    pub lowfps_floor_applies_fps: f32,
    pub lowfps_min_s: f64,
    pub min_recorded_s: f64,
    pub event_window_before_s: f64,
    pub event_window_after_s: f64,
    pub culprit_min_score: f32,
    pub high_conf_share: f32,
    pub high_conf_score: f32,
    pub medium_conf_share: f32,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            warmup_s: 30.0,
            stutter_ratio: 2.5,
            stutter_abs_ms: 20.0,
            stutter_window_s: 2.0,
            stutter_merge_s: 0.5,
            lowfps_window_s: 3.0,
            lowfps_ratio: 0.70,
            lowfps_floor_fps: 30.0,
            lowfps_floor_applies_fps: 40.0,
            lowfps_min_s: 3.0,
            min_recorded_s: 30.0,
            event_window_before_s: 3.0,
            event_window_after_s: 1.0,
            culprit_min_score: 0.4,
            high_conf_share: 0.60,
            high_conf_score: 0.70,
            medium_conf_share: 0.35,
        }
    }
}
