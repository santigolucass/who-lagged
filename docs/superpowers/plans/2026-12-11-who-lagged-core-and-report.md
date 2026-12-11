# Who Lagged? — Plan 1: Analysis Core, Report and Replay

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build everything in Who Lagged? that is not Windows-specific: the session data model and crash-tolerant file format, stutter/low-FPS/crash detection, culprit scoring and verdict, English + pt-BR text, the HTML report with Copy-for-AI, the history index, and a `wl-replay` CLI that turns a session file (real or synthetic) into a report. All of it builds and is tested on the Mac.

**Architecture:** Cargo workspace. `wl-core` holds the model, file format, analysis and text tables (no OS dependencies). `wl-report` turns `(SessionHeader, Analysis, Lang)` into HTML and Copy-for-AI Markdown. `wl-replay` is a CLI over both, plus a synthetic-session generator for demos and tuning. The Windows collectors and tray app (`wl-collect`, `who-lagged`) are **Plan 2**, written after the PresentMon overhead pre-flight below; they only need to produce `Record`s through `SessionWriter`.

**Tech Stack:** Rust stable (2021 edition), `serde` + `postcard` (session file), `insta` (snapshot tests, dev only). No other runtime dependencies in this plan.

**Spec:** `docs/superpowers/specs/2026-12-11-who-lagged-design.md`

## Global Constraints

- `wl-core`, `wl-report`, `wl-replay` compile and pass `cargo test` on macOS and on `x86_64-pc-windows-msvc`; no `cfg(windows)` code in them.
- Analysis code never produces user-facing text: it emits `Culprit`, `Evidence`, numbers. All text comes from `wl-core::text` tables, in English and pt-BR.
- Every verdict is phrased as "likely"; "no clear hardware cause" is a valid outcome.
- Report HTML is one self-contained file: no external URLs, no CDN, no network calls (inline CSS/JS/SVG only).
- Copy-for-AI text ≤ 6,000 characters.
- Thresholds live in one `Thresholds` struct with `Default` matching the spec values.
- Session file loses at most the unflushed tail on a crash; the reader never panics on a truncated or corrupt file.
- Licence: MIT. Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **Truncated/corrupt session file** (game or PC crashed mid-write) → reader returns every complete record plus `truncated = true`; report still renders. Test in Task 1.
2. **Too little data** (0 frames, < 30 s recorded, or entirely paused) → `Analysis` with `Summary::insufficient = true`, no events, report says "not enough data"; no panic, no NaN/∞ in output. Tests in Tasks 3 and 8.
3. **No NVIDIA data** (`Sample.gpu == None` throughout, or `SessionHeader.specs.gpu == None`) → GPU rules return score 0, report shows "GPU data unavailable" instead of charts. Tests in Tasks 4 and 8.
4. **Hostile/odd game names** (`<script>`, `&`, quotes, emoji, Japanese) → escaped in HTML and safe in Copy-for-AI and file names. Tests in Tasks 8 and 9.
5. **Extreme frame times**: uncapped menus at 1,000+ FPS, single frames ≥ 10 s (hang), zero or NaN values → no division by zero; zero/NaN frames are dropped at read time; hangs count as one stutter. Test in Task 3.

---

## Pre-flight on Windows (Lucas, manual, runs in parallel with Tasks 1–10)

Goal: prove the bundled PresentMon fits the overhead budget (spec §5, §9) before Plan 2 is written.

1. Download the latest PresentMon **console** release (`PresentMon-2.x-x64.exe`) from github.com/GameTechDev/PresentMon/releases; note the version and confirm its LICENSE allows redistribution.
2. In an **admin** terminal, run `PresentMon-2.x-x64.exe --help` and save the output (the exact flag names for process targeting, stdout CSV output and stopping on process exit go into Plan 2).
3. Start Overwatch, then run PresentMon targeting it with CSV to stdout piped to `NUL`, and in a second admin terminal:
   `typeperf "\Process(PresentMon*)\% Processor Time" "\Process(PresentMon*)\Working Set - Private" -si 1 -sc 600 -o pm-overwatch.csv`
4. Repeat with Phantom Blade Zero, then once with the constrained setup (game affinity limited to 4 cores in Task Manager, a browser playing a 1080p video).
5. Send the three CSVs and the `--help` output. **Pass:** `% Processor Time ÷ logical cores` averages ≤ 0.6% and private working set ≤ 25 MB. If it fails, Plan 2 starts with a native ETW frame consumer instead.

Also save 5 minutes of PresentMon CSV from each game (`--output_file`) as fixtures for Plan 2's parser.

---

## File Structure

```
Cargo.toml                      workspace: crates/*
LICENSE                         MIT
README.md                       short; build/test commands
crates/wl-core/src/
  lib.rs                        re-exports
  model.rs                      SessionHeader, SystemSpecs, Record, FrameRec, Sample, GpuSample, ThrottleFlags, ProcSnapshot, Marker
  format.rs                     SessionWriter, read_session, Session
  synth.rs                      SessionBuilder (feature "synth"; used by tests, wl-report tests, wl-replay)
  thresholds.rs                 Thresholds + Default
  analysis/mod.rs               analyze(), Analysis, Summary, Event, EventKind
  analysis/frames.rs            active ranges, frame stats, stutter + low-FPS detection
  analysis/window.rs            TelemetryWindow, Baseline
  analysis/rules.rs             Culprit, Evidence, CulpritScore, score_event()
  analysis/verdict.rs           Verdict, Confidence, Finding, build_verdict(), session findings
  retention.rs                  select_for_deletion()
  text/mod.rs                   Lang, Key, t(), culprit_text(), evidence_text(), fmt helpers
  text/en.rs, text/pt_br.rs     tables
crates/wl-report/src/
  lib.rs                        render_html(), ai_text(), render_index(), IndexEntry
  html.rs                       page assembly, escape()
  svg.rs                        fps_timeline_svg(), metric_chart_svg()
  ai.rs                         Copy-for-AI Markdown
crates/wl-replay/src/main.rs    CLI
```

---

### Task 1: Workspace, data model, crash-tolerant session file

**Files:** Create root `Cargo.toml`, `LICENSE`, `README.md`, `.gitignore` (`/target`), `crates/wl-core/{Cargo.toml,src/lib.rs,src/model.rs,src/format.rs}`. Test: `crates/wl-core/tests/format.rs`.

Setup (fold into this task): if `cargo` is missing on the Mac, install rustup (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y`), then `rustup target add x86_64-pc-windows-msvc` and `cargo install cargo-xwin`.

**Interfaces — Produces** (all `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`; times are ms since session start as `f64`):

```rust
pub const FORMAT_VERSION: u16 = 1;
pub struct SessionHeader { pub format_version: u16, pub app_version: String, pub game: GameInfo,
    pub started_at_unix_ms: i64, pub specs: SystemSpecs }
pub struct GameInfo { pub exe: String, pub display_name: String }
pub struct SystemSpecs { pub cpu_model: String, pub logical_cores: u16, pub physical_cores: u16,
    pub ram_total_mb: u32, pub ram_speed_mhz: Option<u32>, pub gpu: Option<GpuSpecs>,
    pub windows_build: String, pub refresh_hz: Option<u32>, pub power_plan: Option<String>,
    pub game_drive: DriveKind }
pub struct GpuSpecs { pub name: String, pub vram_total_mb: u32, pub driver_version: String,
    pub pcie_gen: Option<u8>, pub pcie_width: Option<u8> }
pub enum DriveKind { Ssd, Hdd, Unknown }
pub enum Record { Frame(FrameRec), Sample(Sample), Procs(ProcSnapshot), Marker(Marker) }
pub struct FrameRec { pub t_ms: f64, pub frame_ms: f32, pub gpu_busy_ms: Option<f32>, pub displayed: bool }
pub struct Sample { pub t_ms: f64, pub gpu: Option<GpuSample>, pub cpu_total_pct: f32,
    pub cpu_max_core_pct: f32, pub cpu_perf_pct: f32, pub ram_avail_mb: u32,
    pub commit_used_mb: u32, pub commit_limit_mb: u32, pub hard_faults_per_s: f32,
    pub disk_active_pct: f32, pub disk_queue: f32, pub game_working_set_mb: u32,
    pub self_cpu_pct: f32, pub self_working_set_mb: f32 }
pub struct GpuSample { pub util_pct: u8, pub mem_util_pct: u8, pub vram_used_mb: u32, pub temp_c: u8,
    pub core_mhz: u32, pub mem_mhz: u32, pub power_w: f32, pub power_limit_w: f32,
    pub fan_pct: Option<u8>, pub throttle: ThrottleFlags, pub game_on_this_gpu: Option<bool> }
pub struct ThrottleFlags(pub u64);   // NVML clocks-event-reason bits, verbatim
impl ThrottleFlags { pub const SW_POWER_CAP: u64 = 0x4; pub const HW_SLOWDOWN: u64 = 0x8;
    pub const SW_THERMAL: u64 = 0x20; pub const HW_THERMAL: u64 = 0x40; pub const HW_POWER_BRAKE: u64 = 0x80;
    pub fn thermal(&self) -> bool /* SW_THERMAL|HW_THERMAL|HW_SLOWDOWN */; pub fn power(&self) -> bool /* SW_POWER_CAP|HW_POWER_BRAKE */ }
pub struct ProcSnapshot { pub t_ms: f64, pub top: Vec<ProcUsage> }
pub struct ProcUsage { pub name: String, pub cpu_pct: f32, pub disk_mb_s: f32 }  // cpu_pct of whole machine
pub struct Marker { pub t_ms: f64, pub kind: MarkerKind }
pub enum MarkerKind { Paused, Resumed, GameExited { exit_code: Option<i32> }, Crash(CrashKind) }
pub enum CrashKind { GameCrash { exception_code: Option<u32> }, DriverReset, HardwareError, PcCrash }

pub struct SessionWriter<W: Write> { .. }
impl<W: Write> SessionWriter<W> {
    pub fn new(w: W, header: &SessionHeader) -> io::Result<Self>;
    pub fn write(&mut self, rec: &Record) -> io::Result<()>;   // buffered
    pub fn flush(&mut self) -> io::Result<()>;                  // caller flushes every 5 s
}
pub struct Session { pub header: SessionHeader, pub records: Vec<Record>, pub truncated: bool }
pub fn read_session(r: impl Read) -> Result<Session, FormatError>;  // FormatError: BadMagic, UnsupportedVersion(u16), BadHeader, Io
```

File layout: `b"WLAG"`, `u16` LE version, then frames of `u32` LE length + postcard bytes — first frame is the header, every later frame one `Record`.

- [ ] **Step 1: Write failing tests** in `tests/format.rs`:
  - `roundtrip_all_record_kinds`: write a header + one of each `Record` variant, read back, `assert_eq!` header and records, `truncated == false`.
  - `truncated_tail_keeps_complete_records`: write header + 3 frames, chop the last 5 bytes, read → 2 records, `truncated == true`.
  - `garbage_tail_is_truncation_not_error`: append 7 random bytes → all original records, `truncated == true`.
  - `bad_magic_is_error`, `future_version_is_error` (`UnsupportedVersion(2)`).
  - `empty_body_ok`: header only → 0 records.
- [ ] **Step 2:** `cargo test -p wl-core --test format` → fails to compile (types missing).
- [ ] **Step 3:** Implement `model.rs` and `format.rs` as above. `read_session` stops at the first incomplete or undecodable frame and sets `truncated`. Reject a frame length > 16 MiB as corruption (truncate there).
- [ ] **Step 4:** `cargo test -p wl-core` → all pass. Also `cargo xwin build -p wl-core --target x86_64-pc-windows-msvc` succeeds.
- [ ] **Step 5:** Commit `feat(core): session model and crash-tolerant file format`.

### Task 2: Synthetic session builder

**Files:** Create `crates/wl-core/src/synth.rs` (behind `feature = "synth"`, enabled for wl-core's own tests via `[dev-dependencies] wl-core = { path = ".", features = ["synth"] }` or `cfg(any(test, feature="synth"))`). Test: `crates/wl-core/tests/synth.rs`.

**Interfaces — Produces:**

```rust
pub struct SessionBuilder { .. }
impl SessionBuilder {
    pub fn new(game: &str, duration_s: f64, fps: f64) -> Self;     // healthy defaults: GPU 70% util, 65°C, 1800 MHz, VRAM 4000/8192, CPU 40% total / 60% max core, perf 100%, RAM avail 6000 of 16384, 0 hard faults, disk 5%, self 0.3% / 12 MB, SSD, RTX 5070 specs
    pub fn no_gpu(self) -> Self;                                    // specs.gpu = None, Sample.gpu = None
    pub fn frame_spike(self, at_s: f64, frame_ms: f32) -> Self;     // one long frame
    pub fn fps_between(self, from_s: f64, to_s: f64, fps: f64) -> Self;
    pub fn sample_between(self, from_s: f64, to_s: f64, f: impl Fn(&mut Sample) + 'static) -> Self;
    pub fn procs_at(self, at_s: f64, top: Vec<ProcUsage>) -> Self;
    pub fn marker(self, at_s: f64, kind: MarkerKind) -> Self;
    pub fn build(self) -> Session;    // frames sorted by t_ms, samples every 1 s, procs every 5 s
}
```

Deterministic (no RNG; use a small fixed jitter pattern of ±3% on frame times so medians are realistic).

- [ ] **Step 1:** Tests: `healthy_session_shape` (60 s at 100 fps → 6000 ± 5 frames, 60 samples, 12 proc snapshots); `spike_present` (one frame ≥ 200 ms near 30 s); `sample_override_applies` (temp 87 only in 20–25 s).
- [ ] **Step 2:** Run → fail. **Step 3:** Implement. **Step 4:** Run → pass.
- [ ] **Step 5:** Commit `feat(core): synthetic session builder`.

### Task 3: Frame stats, stutter and low-FPS detection

**Files:** Create `thresholds.rs`, `analysis/frames.rs`, `analysis/mod.rs` (types only for now). Test: `crates/wl-core/tests/frames.rs`.

**Interfaces — Produces:**

```rust
pub struct Thresholds {
    pub warmup_s: f64,               // 30.0  excluded from baseline
    pub stutter_ratio: f32,          // 2.5   × rolling median
    pub stutter_abs_ms: f32,         // 20.0  + rolling median
    pub stutter_window_s: f64,       // 2.0   rolling median window
    pub stutter_merge_s: f64,        // 0.5
    pub lowfps_window_s: f64,        // 3.0
    pub lowfps_ratio: f32,           // 0.70
    pub lowfps_floor_fps: f32,       // 30.0  applies when median fps ≥ lowfps_floor_applies_fps
    pub lowfps_floor_applies_fps: f32, // 40.0
    pub lowfps_min_s: f64,           // 3.0
    pub min_recorded_s: f64,         // 30.0  below this → insufficient
    pub event_window_before_s: f64,  // 3.0
    pub event_window_after_s: f64,   // 1.0
    pub culprit_min_score: f32,      // 0.4
    pub high_conf_share: f32,        // 0.60
    pub high_conf_score: f32,        // 0.70
    pub medium_conf_share: f32,      // 0.35
}
pub struct Summary { pub duration_s: f64, pub recorded_s: f64, pub avg_fps: f32, pub p1_low_fps: f32,
    pub median_frame_ms: f32, pub frame_count: u64, pub insufficient: bool }
pub enum EventKind { Stutter, LowFps, Crash(CrashKind) }
pub struct Event { pub id: u32, pub kind: EventKind, pub start_ms: f64, pub end_ms: f64,
    pub lost_ms: f32, pub worst_frame_ms: f32, pub min_fps: Option<f32>, pub culprits: Vec<CulpritScore> }  // culprits filled in Task 5
pub(crate) fn active_ranges(session: &Session) -> Vec<(f64, f64)>;  // excludes Paused..Resumed; open pause runs to end
pub(crate) fn frame_summary(frames: &[FrameRec], active: &[(f64,f64)], th: &Thresholds) -> Summary;
pub(crate) fn detect_stutters(frames: &[FrameRec], active: &[(f64,f64)], th: &Thresholds) -> Vec<Event>;
pub(crate) fn detect_low_fps(frames: &[FrameRec], active: &[(f64,f64)], summary: &Summary, th: &Thresholds) -> Vec<Event>;
```

Rules (from spec §8.5):
- Frames with `frame_ms` ≤ 0 or non-finite are dropped. Only frames inside active ranges count.
- `median_frame_ms` and `p1_low_fps` (fps at the 99th-percentile frame time) use active frames after `warmup_s`; if fewer than `min_recorded_s` of active time remain after warm-up, use all active frames; if total active time < `min_recorded_s` or 0 frames, `insufficient = true` and detectors return empty.
- Stutter: `frame_ms > max(stutter_ratio × m, m + stutter_abs_ms)` where `m` = median of frames in the preceding `stutter_window_s` (recompute `m` every 0.25 s for speed). Stutter frames < `stutter_merge_s` apart merge; `lost_ms = Σ(frame_ms − m)`; `worst_frame_ms` = max. A single 10 s hang = one event.
- Low FPS: rolling `lowfps_window_s` average fps (frames ÷ window) below `max(lowfps_ratio × median_fps, if median_fps ≥ lowfps_floor_applies_fps { lowfps_floor_fps } else { 0 })` for ≥ `lowfps_min_s` → one event over that span; `lost_ms` = span × (1 − avg_fps/median_fps); `min_fps` set.

- [ ] **Step 1:** Tests using `SessionBuilder`:
  - `healthy_has_no_events` (300 s at 60 fps).
  - `single_spike_is_one_stutter` (spike 250 ms at 120 s → 1 event, `worst_frame_ms ≥ 250`, `lost_ms ≈ 233 ± 5`).
  - `close_spikes_merge` (spikes at 100.0 s and 100.3 s → 1 event; at 100 s and 101 s → 2).
  - `low_fps_period_detected` (60 fps, 30 fps between 200–210 s → 1 LowFps, start within ±1 s of 200, `min_fps < 35`).
  - `floor_applies` (median 42 fps, dip to 29.7 fps for 5 s → LowFps detected only because of the 30 fps floor, since 29.7 > 0.7 × 42 = 29.4).
  - `paused_range_ignored` (spike inside Paused..Resumed → none).
  - `insufficient_data` (20 s session → `insufficient`, no events; 0 frames → same, no NaN in Summary).
  - `uncapped_and_hang` (1,200 fps menu for 60 s then 60 fps; a 12 s hang frame → exactly 1 stutter for the hang, no panic).
  - `zero_and_nan_frames_dropped`.
- [ ] **Step 2:** Run → fail. **Step 3:** Implement. **Step 4:** Run → pass.
- [ ] **Step 5:** Commit `feat(core): stutter and low-fps detection`.

### Task 4: Telemetry windows and culprit rules

**Files:** Create `analysis/window.rs`, `analysis/rules.rs`. Test: `crates/wl-core/tests/rules.rs`.

**Interfaces — Consumes:** `Session`, `Event`, `Thresholds`. **Produces:**

```rust
pub struct Baseline { pub gpu_util: f32, pub gpu_temp: f32, pub gpu_core_mhz: f32, pub cpu_perf: f32,
    pub hard_faults: f32, pub cpu_total: f32 }   // medians over active, post-warm-up samples; NaN-free (0 when absent)
pub(crate) fn baseline(session: &Session, active: &[(f64,f64)], th: &Thresholds) -> Baseline;
pub(crate) struct TelemetryWindow<'a> { pub samples: Vec<&'a Sample>, pub procs: Vec<&'a ProcSnapshot>, pub markers: Vec<&'a Marker> }
pub(crate) fn window_for(session: &Session, ev: &Event, th: &Thresholds) -> TelemetryWindow<'_>; // [start − before, end + after]

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Culprit { GpuThermal, GpuPowerLimit, GpuMaxed, VramFull, RamFull, DiskBottleneck,
    CpuBottleneck, CpuThrottling, BackgroundApp, OnIntegratedGpu, DriverOrHardware, Unknown }
pub enum Evidence { GpuTemp { c: u8 }, ThermalThrottleFlag, ClockDrop { from_mhz: u32, to_mhz: u32 },
    PowerAtLimit { w: f32, limit_w: f32 }, PowerCapFlag, GpuUtil { pct: u8 },
    VramUsed { used_mb: u32, total_mb: u32 }, RamAvail { mb: u32, pct: f32 }, CommitNearLimit { used_mb: u32, limit_mb: u32 },
    HardFaults { per_s: f32, baseline: f32 }, DiskActive { pct: f32, hdd: bool }, DiskQueue { q: f32 },
    CpuMaxCore { pct: f32 }, CpuTotal { pct: f32 }, CpuPerf { pct: f32, baseline: f32 },
    BackgroundProc { name: String, cpu_pct: f32, disk_mb_s: f32 }, DriverReset, HardwareError }
pub struct CulpritScore { pub culprit: Culprit, pub score: f32, pub evidence: Vec<Evidence> }
pub(crate) fn score_event(ev: &Event, w: &TelemetryWindow, base: &Baseline, specs: &SystemSpecs) -> Vec<CulpritScore>; // sorted desc, only score > 0
```

Scoring (peak value in window unless noted; each rule returns 0 when its data is absent):

| Culprit | Score |
|---|---|
| GpuThermal | 0.9 if any sample has `throttle.thermal()`; else 0.5 if temp ≥ 83 °C **and** core clock ≥ 10% below baseline; else 0 |
| GpuPowerLimit | 0.8 if `throttle.power()` and power ≥ 95% of limit; 0.5 if power ≥ 98% of limit only |
| GpuMaxed | LowFps only: 0.7 if mean util ≥ 95% and no thermal/power flag |
| VramFull | 0.8 if used ≥ 95% of `vram_total_mb` and rising across window; 0.6 if ≥ 95% flat |
| RamFull | 0.85 if (avail < 10% of total **or** commit ≥ 95% of limit) **and** hard faults ≥ max(3×baseline, 50/s); 0.5 if only one of the two |
| DiskBottleneck | 0.75 if disk active ≥ 90% or queue ≥ 2; +0.1 if HDD (cap 0.85) |
| CpuBottleneck | 0.75 if (max core ≥ 95% or total ≥ 90%) and GPU util < 85% (or GPU absent → 0.5) |
| CpuThrottling | 0.7 if `cpu_perf_pct` ≤ 0.8 × baseline while total CPU ≥ 50% |
| BackgroundApp | 0.7 if a non-game process has cpu_pct ≥ 15 or disk ≥ 50 MB/s in window and is ≥ 2× its value in the nearest snapshot before the window; evidence names the process |
| DriverOrHardware | 0.95 if a `Crash(DriverReset)` or `Crash(HardwareError)` marker is in the window |

- [ ] **Step 1:** Tests, one per culprit, each a `SessionBuilder` session with a 300 ms spike at 150 s and the matching `sample_between(147, 151, …)` condition; assert the top culprit and that the score matches the table. Plus: `healthy_spike_scores_nothing` (top score < 0.4); `no_gpu_skips_gpu_rules` (`no_gpu()` + temp irrelevant → no Gpu* culprit, no panic); `background_app_named` (procs_at 150 s `chrome.exe` 40% CPU, before 2% → evidence contains `"chrome.exe"`).
- [ ] **Step 2:** Run → fail. **Step 3:** Implement. **Step 4:** Run → pass.
- [ ] **Step 5:** Commit `feat(core): culprit rules`.

### Task 5: Crash events, session findings, verdict, `analyze()`

**Files:** Create `analysis/verdict.rs`; complete `analysis/mod.rs`. Test: `crates/wl-core/tests/analyze.rs`.

**Interfaces — Produces:**

```rust
pub enum Confidence { High, Medium, Low }
pub struct RankedCulprit { pub culprit: Culprit, pub lost_ms: f32, pub events: u32 }
pub struct Verdict { pub top: Option<Culprit>, pub confidence: Option<Confidence>, pub ranked: Vec<RankedCulprit> } // top None = no problems
pub enum Finding { OnIntegratedGpu, GameCrashed { exception_code: Option<u32> }, DriverReset, PcCrashed, GpuDataUnavailable, Truncated }
pub struct SelfUsage { pub avg_cpu_pct: f32, pub max_working_set_mb: f32 }
pub struct Analysis { pub summary: Summary, pub events: Vec<Event>, pub verdict: Verdict,
    pub findings: Vec<Finding>, pub self_usage: SelfUsage, pub baseline: Baseline }
pub fn analyze(session: &Session, th: &Thresholds) -> Analysis;
```

- Crash markers become `EventKind::Crash` events (zero duration, `lost_ms` 0) and also `Finding`s. `GameExited { exit_code: Some(c) }` with `c != 0` and no crash marker → `Finding::GameCrashed { exception_code: Some(c as u32) }`.
- Each event's `culprits` = `score_event(..)`; if the best score < `culprit_min_score`, culprits = `[Unknown, score 0]`.
- Verdict: for each event, its top culprit gets `lost_ms × score` (Unknown gets `lost_ms × 1`). Rank by that sum. `top` = first non-Unknown if it has ≥ 25% of total weighted lost time, else `Unknown`. Confidence: High if top share ≥ `high_conf_share` and its mean score ≥ `high_conf_score`; Medium if share ≥ `medium_conf_share`; else Low. No events → `top None`.
- `OnIntegratedGpu` finding when `specs.gpu` is Some and ≥ 80% of samples have `gpu.game_on_this_gpu == Some(false)`; it is also ranked first in `Verdict.ranked` with all lost time when present (it explains everything).
- `GpuDataUnavailable` when no sample has `gpu`. `Truncated` when `session.truncated`.

- [ ] **Step 1:** Tests: `thermal_session_verdict_high` (10 spikes all during thermal-throttle windows → top GpuThermal, High); `mixed_session_medium` (6 thermal + 4 disk → top GpuThermal, Medium); `noise_only_unknown` (spikes with healthy telemetry → top Unknown); `no_events_no_verdict`; `game_crash_finding` (GameExited exit_code `-1073741819` → GameCrashed with `0xC0000005`); `integrated_gpu_finding`; `self_usage_averaged`; `analysis_has_no_nan` (`Analysis` and its parts derive `Serialize`; serialize with `serde_json` (dev-dependency) in the test, assert no `"NaN"`/`null` where numbers expected — make all floats finite).
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** Commit `feat(core): verdict and analyze()`.

### Task 6: Text tables (English, pt-BR)

**Files:** Create `text/mod.rs`, `text/en.rs`, `text/pt_br.rs`. Test: `crates/wl-core/tests/text.rs`.

**Interfaces — Produces:**

```rust
pub enum Lang { En, PtBr }
impl Lang { pub fn from_windows_locale(tag: &str) -> Lang /* "pt-*" → PtBr, else En */; pub fn code(&self) -> &'static str /* "en","pt-BR" */ }
pub enum Key { VerdictLikely, ConfHigh, ConfMedium, ConfLow, NoProblems, NotEnoughData, GpuDataUnavailable,
    AvgFps, Low1Fps, Duration, Stutters, LowFpsPeriods, Crashes, WhatYouCanTry, OtherFindings, AdvancedDetails,
    EventTable, ColTime, ColKind, ColWorstFrame, ColCulprit, ColEvidence, SystemSpecs, SelfUsage, CopyForAi, Copied,
    PausedRange, History, ReportTruncated, AiPromptIntro }
pub fn t(lang: Lang, key: Key) -> &'static str;          // exhaustive match per language → compiler enforces completeness
pub struct CulpritText { pub title: &'static str, pub what: &'static str, pub why: &'static str, pub advice: &'static [&'static str] }
pub fn culprit_text(lang: Lang, c: Culprit) -> CulpritText;
pub fn finding_text(lang: Lang, f: &Finding) -> String;
pub fn evidence_text(lang: Lang, e: &Evidence) -> String;  // e.g. En "GPU reached 84 °C", PtBr "A GPU chegou a 84 °C"
pub fn fmt_duration(lang: Lang, secs: f64) -> String;     // "1h 12m", "4m 05s"
```

Copy is plain, friendly, second person, no jargon in `title`/`what` (jargon allowed in evidence). Advice per culprit, 2–4 items, from spec §8.5.7 (e.g. GpuThermal: clean dust from the GPU fans, improve case airflow, lower graphics settings or cap FPS; DiskBottleneck: move the game to an SSD, close downloads/updates; BackgroundApp: close the named app while playing; OnIntegratedGpu: set the game to "High performance" in Windows Settings › Display › Graphics). `Unknown.what` says no clear hardware cause was found and that shader compilation or the game itself are common reasons.

- [ ] **Step 1:** Tests: `every_culprit_has_text_in_both_langs` (non-empty title/what/why, 2–4 advice, for all `Culprit` variants × both langs — keep an `ALL_CULPRITS` const); `evidence_formats` (a couple of exact strings in each language); `locale_mapping` (`"pt-BR"`, `"pt-PT"` → PtBr; `"en-US"`, `"es-ES"`, `""` → En); `durations` (`4352.0` → `"1h 12m"`, `245.0` → `"4m 05s"`).
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** Commit `feat(core): english and pt-BR text`.

### Task 7: Copy-for-AI text

**Files:** Create `crates/wl-report/{Cargo.toml,src/lib.rs,src/ai.rs}`. Test: `crates/wl-report/tests/ai.rs` (insta snapshots).

**Interfaces — Produces:** `pub fn ai_text(header: &SessionHeader, a: &Analysis, lang: Lang) -> String`.

Markdown, in order: `t(AiPromptIntro)` (the prompt: act as a PC gaming performance expert, explain the likely cause in simple terms, give step-by-step fixes ordered by effort, ask questions if something is unclear; answer in the report's language), `## System` (specs one line each), `## Session` (game, duration, avg/1% low FPS, counts), `## Verdict` (title, confidence, ranked culprits with share), `## Findings`, `## Events` (Markdown table, top 20 by `lost_ms`: time mm:ss, kind, worst frame ms, culprit, evidence joined by "; "), `## Baseline` (median GPU util/temp/clock, CPU, hard faults). If over 6,000 chars, drop events from the bottom until it fits.

- [ ] **Step 1:** Tests: snapshot `ai_thermal_en`, `ai_thermal_pt` (session from Task 5's thermal scenario); `ai_under_limit` (session with 500 spikes → `len() ≤ 6000`, still contains `## Verdict`); `ai_insufficient` (contains `t(NotEnoughData)`).
- [ ] **Step 2–4:** fail → implement → `cargo insta review`, accept after reading → pass.
- [ ] **Step 5:** Commit `feat(report): copy-for-AI text`.

### Task 8: HTML report with SVG charts

**Files:** Create `html.rs`, `svg.rs`; extend `lib.rs`. Test: `crates/wl-report/tests/html.rs`.

**Interfaces — Produces:**

```rust
pub fn render_html(session: &Session, a: &Analysis, lang: Lang) -> String;
pub(crate) fn escape(s: &str) -> String;   // & < > " '
pub(crate) fn fps_timeline_svg(session: &Session, a: &Analysis, width: u32, height: u32) -> String; // ≤ 1500 points (1 s buckets or coarser), red ticks for stutters, orange bands for low FPS, black ✕ for crashes, grey bands for paused
pub(crate) fn metric_chart_svg(points: &[(f64, f32)], unit: &str, width: u32, height: u32) -> String;
```

Layout follows spec §8.6: header line, verdict block (`culprit_text` title + what + why + advice list, confidence badge, "N of M problems" sentence), FPS timeline, "Other things we noticed" (findings + ranked culprits 2–3), `<details>` Advanced: event table, charts for GPU temp, GPU clock, GPU util, VRAM, CPU total/max core, RAM available, disk active (each omitted when data absent; `GpuDataUnavailable` text instead of GPU charts), system specs, self-usage line ("Who Lagged? used X% CPU and Y MB"). **Copy for AI** button copies a hidden `<textarea>` holding `ai_text(..)` via `navigator.clipboard.writeText` with `document.execCommand('copy')` fallback, then shows `t(Copied)`. `<html lang>` = `lang.code()`. Inline CSS; readable in light and dark (`prefers-color-scheme`). No `http://` or `https://` anywhere in the output.

- [ ] **Step 1:** Tests: `report_contains_verdict` (thermal session, En → contains GpuThermal title and "High"/its text); `report_pt` (PtBr → `lang="pt-BR"`, pt title); `report_self_contained` (no `http://`, `https://`, `<script src`, `<link`); `game_name_escaped` (display name `<script>alert(1)</script> & "x"` → raw string absent, escaped form present); `no_gpu_report` (`no_gpu()` → contains GpuDataUnavailable text, no GPU chart titles); `insufficient_report` (renders, contains NotEnoughData); `truncated_report` (contains ReportTruncated); `timeline_points_capped` (2 h session → polyline ≤ 1500 points); `no_nan_in_svg`.
- [ ] **Step 2–4:** fail → implement → pass. Write one report to `target/demo-thermal.html` in a test helper and open it in a browser to eyeball layout.
- [ ] **Step 5:** Commit `feat(report): html report`.

### Task 9: History index and retention

**Files:** Create `crates/wl-core/src/retention.rs`; add `render_index` to `wl-report`. Tests: `crates/wl-core/tests/retention.rs`, `crates/wl-report/tests/index.rs`.

**Interfaces — Produces:**

```rust
// wl-core
pub struct StoredSession { pub dir_name: String, pub started_at_unix_ms: i64, pub bytes: u64 }
pub fn select_for_deletion(all: &[StoredSession], max_count: usize /*50*/, max_bytes: u64 /*1 GiB*/) -> Vec<String>; // oldest first until both limits hold; never the newest
pub fn session_dir_name(started_at_unix_ms: i64, game_display_name: &str) -> String; // "2026-12-11_2104_Cyberpunk-2077"; UTC; name sanitized to [A-Za-z0-9-], max 40 chars, "game" if empty
// wl-report
pub struct IndexEntry { pub dir_name: String, pub game: String, pub started_at_unix_ms: i64, pub duration_s: f64,
    pub avg_fps: f32, pub top: Option<Culprit>, pub confidence: Option<Confidence> }
pub fn render_index(entries: &[IndexEntry], lang: Lang) -> String; // newest first, links to "sessions/<dir>/report.html"
```

- [ ] **Step 1:** Tests: `keeps_50_newest`; `bytes_limit` (5 × 300 MB → delete 2 oldest); `never_deletes_newest` (single 2 GB session → nothing); `dir_name_sanitized` (`"Phantom Blade Zero"`, `"<x>/..\\"`, `"原神"` → safe names, no path separators or dots); `index_newest_first_and_escaped`.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5:** Commit `feat: history index and retention`.

### Task 10: `wl-replay` CLI, demo scenarios, performance check

**Files:** Create `crates/wl-replay/{Cargo.toml,src/main.rs}`; `crates/wl-core/src/synth.rs` gains `pub fn scenario(name: &str) -> Option<Session>` with `healthy`, `gpu-thermal`, `vram-full`, `ram-swap`, `disk-hdd`, `cpu-bound`, `background-chrome`, `integrated-gpu`, `game-crash`. Test: `crates/wl-replay/tests/cli.rs`.

**Interfaces — Produces:** CLI (std args only, no clap):
- `wl-replay <file.wlg> [-o out.html] [--lang en|pt-br] [--ai]` → writes report (default `<file>.html` beside input); `--ai` prints Copy-for-AI text to stdout instead.
- `wl-replay --demo <scenario> -o file.wlg` → writes a synthetic session file via `SessionWriter`.
- Exit code 0 ok; 2 usage error (prints usage); 1 read error (message names the file). Truncated input still renders, with a stderr note.

- [ ] **Step 1:** Tests (`assert_cmd`-free; use `std::process::Command` on `env!("CARGO_BIN_EXE_wl-replay")`): `demo_then_replay_roundtrip` for every scenario (exit 0; HTML contains that scenario's expected culprit title); `ai_flag_prints_markdown`; `missing_file_exit_1`; `bad_args_exit_2`; `truncated_file_still_renders`.
- [ ] **Step 2–4:** fail → implement → pass.
- [ ] **Step 5: Performance check.** Add `#[ignore]` test `analyze_one_hour_240fps_fast`: build a 3,600 s 240 fps session with 50 spikes, `analyze` + `render_html` in `--release` < 2 s. Run `cargo test --release -p wl-replay -- --ignored`. Expected: pass.
- [ ] **Step 6:** `cargo xwin build --release -p wl-replay --target x86_64-pc-windows-msvc` succeeds. Write all demo reports to `demo/` (gitignored) for Lucas to look at.
- [ ] **Step 7:** Commit `feat: wl-replay CLI and demo scenarios`.

---

## Next: Plan 2 (written after the pre-flight results)

`wl-collect` (PresentMon child process + CSV parser against Lucas's captured fixtures, NVML, PDH/NT counters, process snapshots, event-log crash checks), `who-lagged` app (tray, game watcher, state machine, `SessionWriter` with 5 s flush, scheduled-task autostart, settings, retention, report opening), packaging zip, Windows manual test checklist and overhead test on Lucas's PC.
