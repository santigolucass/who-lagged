# Who Lagged? — Plan 2: Windows Collectors and Tray App

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turn Plan 1's engine into the app players run: `who-lagged.exe` sits in the tray, notices a game, records PresentMon frames plus NVIDIA/Windows telemetry into a `session.wlg`, checks for crashes, and opens the report when the game exits. Shipped as a zip with the bundled PresentMon.

**Architecture:** Two new crates. `wl-collect` holds the collectors behind four traits (`FrameSource`, `TelemetrySource`, `ProcessSource`, `CrashSource`). Its pure parts compile and are tested on the Mac: the PresentMon CSV parser, the process-usage diff, event classification and the fakes. Its Windows parts sit under `#[cfg(windows)]`. `who-lagged` is the app. Its pure parts are tested on the Mac: the `Recorder` state machine, the game-detection logic, settings, storage, finalize/recovery and the autostart command line. The tray, the Win32 message loop and the OS game probe are `#[cfg(windows)]`; on other OSes `main` prints "Windows only" and exits 1. Windows-only code is compile-checked on the Mac with `cargo xwin` and tested by Lucas with the checklist from Task 11.

**Tech Stack:** Rust stable 2021. `windows` 0.101 (Win32 + Wdk bindings, Windows targets only), `nvml-wrapper` 0.13 (loads `nvml.dll` at runtime, so a PC without NVIDIA still starts), `toml` 1 (settings), `embed-manifest` 1 (build-dependency, requireAdministrator manifest). PresentMon 2.6.1 console exe, bundled and not built by us.

**Spec:** `docs/superpowers/specs/2026-12-11-who-lagged-design.md` (Plan 1: `docs/superpowers/plans/2026-12-11-who-lagged-core-and-report.md`)

## Global Constraints

- Overhead budget (spec §5): whole app including PresentMon averages < 1% total CPU; no burst > 5% of one core for > 100 ms; < 40 MB working set in total (ours < 15 MB); at most one disk flush every 5 s; < 50 MB per hour of session data.
- Our process runs at `BELOW_NORMAL_PRIORITY_CLASS` and starts PresentMon at the same class. Nothing touches the game process except `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE` (no injection, no module reads, no `PROCESS_VM_READ`).
- Idle cost is about zero: PresentMon is not running, and only the 3 s watcher poll runs.
- No kernel driver. CPU throttling comes from `% Processor Performance` only.
- Windows 10 22H2 and 11, x64. Runs elevated via the manifest; autostart via a Task Scheduler logon task with highest privileges.
- All user-facing text (tray menu, tooltips, message boxes) goes in `wl-core::text` tables, in EN and pt-BR, with every key in both.
- `wl-core`, `wl-report` and `wl-replay` gain no Windows dependencies. `cargo test --workspace` stays green on macOS, and `cargo xwin build --release --target x86_64-pc-windows-msvc` succeeds.
- Data lives in `%LOCALAPPDATA%\WhoLagged\`: `sessions\<dir>\session.wlg`, `report.html`, `index.html`, `settings.toml`. Retention is 50 sessions or 1 GB.
- Session folder names and report dates use the player's **local** time (`SessionHeader::local_start_ms()`).
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. No push, remote or PR without Lucas's OK.

## Review Focus

1. **Portuguese (or any non-English) Windows.** PDH counter names are localized, so counters must be added with `PdhAddEnglishCounterW`. On a pt-BR PC every Sample field must be filled, not zero. This item is on the Task 11 checklist, and Task 7 must use the English-name API.
2. **PresentMon missing, blocked, or an ETW session left over from a crash.** PresentMon starts with `--stop_existing_session --session_name WhoLagged`. If it can't start, recording continues with telemetry only, and the report shows "not enough data" instead of hanging. The test is in Task 5 (`frame_source_error_still_writes_session`).
3. **No NVIDIA GPU, or `nvml.dll` missing.** The app starts, every `Sample.gpu` is `None`, and `specs.gpu` is `None`. The test is in Task 2 (`recorder_without_gpu`), and the scenario is on the Task 11 checklist.
4. **The game exits while paused, alt-tab, or a second game starts.** Losing foreground never ends a session; only process exit does. A second game is ignored until the first ends. Exiting while paused still finalizes. Tests are in Tasks 2 and 3.
5. **App killed or PC crashed mid-session.** On the next start, an unfinished session (with a `recording` lock file) gets a report. A `PcCrash` marker is added when `Kernel-Power 41` or a BugCheck appears after the last record. The test is in Task 4 (`recover_unfinished_adds_pc_crash`).

---

## File Structure

```
crates/wl-collect/
  Cargo.toml                 windows + nvml-wrapper only under [target.'cfg(windows)'.dependencies]
  src/lib.rs                 traits + re-exports
  src/presentmon.rs          ColumnMap, parse_header, parse_row (pure); PresentMonSource (std::process, cross-platform)
  src/procs.rs               ProcCounters, top_procs (pure)
  src/crash.rs               EventRecord, classify_event, crash_queries (pure)
  src/fake.rs                FakeFrames, FakeTelemetry, FakeProcs, FakeCrashes
  src/win/mod.rs             #[cfg(windows)]
  src/win/nvml.rs            NvmlTelemetry (GPU sample + GpuSpecs)
  src/win/pdh.rs             PdhTelemetry (CPU/RAM/disk/self) + WinTelemetry combining NVML + PDH
  src/win/specs.rs           system_specs(game_exe_path)
  src/win/ntprocs.rs         NtProcessSource
  src/win/eventlog.rs        EventLogCrashes
crates/who-lagged/
  Cargo.toml, build.rs       manifest (requireAdministrator, PerMonitorV2 DPI)
  src/main.rs                cfg(windows) → app::run(); else "Windows only"
  src/recorder.rs            Recorder state machine (pure, uses traits)
  src/detect.rs              WindowInfo, is_game_candidate, GameWatcher, display_name, IGNORE_EXES (pure)
  src/settings.rs            Settings load/save (toml)
  src/storage.rs             Paths, new_session_dir, finalize_session, recover_unfinished, rebuild_index
  src/autostart.rs           schtasks_create_args / schtasks_delete_args (pure) + run (cfg windows)
  src/win/app.rs             message-only window, timers, single instance, ties everything together
  src/win/tray.rs            Shell_NotifyIconW, runtime-drawn icons, popup menu
  src/win/probe.rs           foreground window → WindowInfo; process exit wait
crates/wl-core/src/text/*    + tray keys
scripts/package.sh           cargo xwin release build → dist/WhoLagged-<ver>-win64.zip
docs/windows-test-checklist.md
README.md / README.pt-BR.md  install, SmartScreen note, privacy
THIRD_PARTY_LICENSES.md
```

---

### Task 1: `wl-collect` crate, traits, fakes, PresentMon CSV parser

**Files:** create `crates/wl-collect/{Cargo.toml,src/lib.rs,src/presentmon.rs,src/fake.rs}`, test `crates/wl-collect/tests/presentmon.rs`.

**Interfaces:**
- Consumes: `wl_core::model::{FrameRec, Sample, GpuSpecs, SystemSpecs, ProcSnapshot, CrashKind}`.
- Produces:
  - `pub trait FrameSource { fn drain(&mut self, out: &mut Vec<FrameRec>) -> Result<(), CollectError>; fn stop(&mut self); }`. Frame `t_ms` is already on the session clock.
  - `pub trait TelemetrySource { fn sample(&mut self, t_ms: f64) -> Sample; }`. It never fails; missing values are 0 or `None`.
  - `pub trait ProcessSource { fn snapshot(&mut self, t_ms: f64) -> ProcSnapshot; }`
  - `pub trait CrashSource { fn crashes_between(&mut self, game_exe: &str, from_unix_ms: i64, to_unix_ms: i64) -> Vec<(i64, CrashKind)>; }`. It returns (unix ms, kind).
  - `pub enum CollectError { Stopped(String), Io(std::io::Error) }`
  - `pub struct ColumnMap { time, between_presents, between_display: Option<usize>, gpu_busy: Option<usize>, pid: Option<usize> }`
  - `pub fn parse_header(line: &str) -> Option<ColumnMap>`. It strips a UTF-8 BOM and requires `TimeInMs` and `MsBetweenPresents`.
  - `pub fn parse_row(map: &ColumnMap, line: &str, offset_ms: f64) -> Option<FrameRec>`:
    - `t_ms = offset_ms + TimeInMs`
    - `frame_ms = MsBetweenPresents`
    - `gpu_busy_ms = MsGPUBusy`, with `NA` → None
    - `displayed = MsBetweenDisplayChange != NA`
    - It returns None for NA/non-finite/≤0 frame times or malformed rows.
  - Fakes: `FakeFrames { batches: VecDeque<Result<Vec<FrameRec>, CollectError>> }`, `FakeTelemetry { gpu: bool }` (returns `synth::default_sample`-like values), `FakeProcs`, `FakeCrashes(Vec<(i64, CrashKind)>)`.

- [ ] **Step 1: Write failing tests** in `tests/presentmon.rs`:
  - `header_with_bom_is_parsed`: map from the fixture's first line; `between_display.is_some()` and `gpu_busy.is_some()`.
  - `fixture_parses_to_frames`: every line of `testdata/presentmon/overwatch-2.6.1-excerpt.csv` after the header, with offset 1000.0. Assert there are ≥ 1990 frames; the first `t_ms` is ≈ 1017.3471 (±0.001); the mean `frame_ms` gives 120–200 fps; all `t_ms` are non-decreasing.
  - `na_and_garbage_rows_are_skipped`: a row with `MsBetweenPresents` = `NA`, a row with too few columns, and an empty line all return None.
  - `missing_required_column_rejects_header`: a header without `MsBetweenPresents` → None.
- [ ] **Step 2:** `cargo test -p wl-collect --test presentmon`. Expected: compile failure (crate is empty).
- [ ] **Step 3:** Implement the crate. Split on `,` with no quoting, since PresentMon names never contain commas (ledger a ruling if the fixture disagrees). Add the workspace deps. Put Windows deps under `[target.'cfg(windows)'.dependencies]`.
- [ ] **Step 4:** Run the same command. Expected: 4 passed.
- [ ] **Step 5:** Commit `feat(collect): traits, fakes and PresentMon CSV parser`.

### Task 2: `Recorder` state machine

**Files:** create `crates/who-lagged/{Cargo.toml,src/main.rs,src/recorder.rs}`, test `crates/who-lagged/tests/recorder.rs`.

**Interfaces:**
- Consumes: the Task 1 traits and fakes; `wl_core::format::SessionWriter`; `wl_core::model::*`.
- Produces:
  - `pub struct Sources { pub frames: Box<dyn FrameSource>, pub telemetry: Box<dyn TelemetrySource>, pub procs: Box<dyn ProcessSource> }`
  - `pub enum RecState { Recording, Paused }`
  - `impl Recorder<W: Write>`:
    - `fn start(w: W, header: &SessionHeader, src: Sources) -> io::Result<Self>`
    - `fn tick(&mut self, now_ms: f64) -> io::Result<()>`
    - `fn pause(&mut self, now_ms: f64)`
    - `fn resume(&mut self, now_ms: f64)`
    - `fn state(&self) -> RecState`
    - `fn frame_error(&self) -> Option<&str>`
    - `fn finish(self, now_ms: f64, exit_code: Option<i32>) -> io::Result<W>`
  - The `now_ms` arguments are session-clock ms. The caller passes `Instant` deltas, so tests drive time.
- Behaviour (spec §8.1, §8.4):
  - Each tick drains frames into the writer.
  - Telemetry is sampled when ≥ 1000 ms have passed since the last sample, and processes when ≥ 5000 ms have passed.
  - `flush()` runs when ≥ 5000 ms have passed since the last flush, and never more often.
  - While paused, frames are drained and discarded, and no samples or snapshots are taken. `Paused`/`Resumed` markers go out at the pause and resume times.
  - A `FrameSource` error is stored once (`frame_error`) and frames stop. Telemetry continues.
  - `finish` writes `GameExited { exit_code }`, then flushes, then stops the frame source.

- [ ] **Step 1: Write failing tests**, each writing into a `Vec<u8>` and reading back with `read_session`:
  - `samples_every_second_procs_every_five`: tick every 250 ms for 10 s. Expect 10 `Sample`s (±1) and 2 `Procs` (±1).
  - `flushes_at_most_every_five_seconds`: use a writer that counts `flush` calls. Over 12 s of ticks, expect ≤ 3 flushes before `finish`.
  - `pause_drops_frames_and_marks`: frames arrive every tick. Pause at 3 s and resume at 6 s. There are no frames with t in (3000, 6000), and Paused/Resumed markers exist at 3000/6000.
  - `exit_while_paused_finishes`: pause, then `finish(…, Some(0))`. The file has `GameExited` last, and `analyze` doesn't panic.
  - `frame_source_error_still_writes_session` (Review Focus 2): FakeFrames returns `Err` on its first drain. `frame_error()` is Some, samples are still written, and `analyze(...).summary.insufficient` is true.
  - `recorder_without_gpu` (Review Focus 3): `FakeTelemetry { gpu: false }` gives every Sample `gpu == None`, and the report renders.
- [ ] **Step 2:** `cargo test -p who-lagged --test recorder`. Expected: compile failure.
- [ ] **Step 3:** Implement. `main.rs` contains `#[cfg(not(windows))] fn main() { eprintln!("Who Lagged? runs on Windows only."); std::process::exit(1) }` and a `#[cfg(windows)]` main calling `win::app::run()`. That stub returns until Task 10. Expose the modules through `src/lib.rs` so integration tests reach them.
- [ ] **Step 4:** Run the tests. Expected: 6 passed. Then run `cargo test --workspace`; it must be all green.
- [ ] **Step 5:** Commit `feat(app): session recorder state machine`.

### Task 3: Game detection logic

**Files:** create `crates/who-lagged/src/detect.rs`, test `crates/who-lagged/tests/detect.rs`.

**Interfaces:**
- Produces:
  - `pub struct WindowInfo { pub pid: u32, pub exe: String /* file name, lowercase */, pub exe_path: String, pub covers_monitor: bool, pub on_nvidia_graphics: bool, pub title: String, pub file_description: Option<String> }`
  - `pub const IGNORE_EXES: &[&str]`. It holds at least: explorer.exe, dwm.exe, searchhost.exe, startmenuexperiencehost.exe, applicationframehost.exe, chrome.exe, msedge.exe, firefox.exe, opera.exe, brave.exe, vlc.exe, mpc-hc64.exe, discord.exe, obs64.exe, steam.exe, steamwebhelper.exe, epicgameslauncher.exe, battle.net.exe, eadesktop.exe, galaxyclient.exe, upc.exe, spotify.exe, who-lagged.exe, presentmon.exe, nvidia app.exe, nvcontainer.exe, taskmgr.exe.
  - `pub fn is_game_candidate(w: &WindowInfo, never_track: &[String]) -> bool`. It returns `(covers_monitor || on_nvidia_graphics) && exe not in IGNORE_EXES ∪ never_track`, case-insensitive.
  - `pub fn display_name(w: &WindowInfo) -> String`. It tries a non-empty trimmed FileDescription, then the title, then the exe name without `.exe`.
  - `pub struct GameWatcher`:
    - `fn observe(&mut self, now_ms: u64, fg: Option<&WindowInfo>, never_track: &[String]) -> Option<WindowInfo>`. It returns the window once the same pid has been a candidate in the foreground continuously for ≥ 10 000 ms.
    - `fn reset(&mut self)`
- Ruling: "never track" is offered from the tray only, because the report is a static file and cannot change settings. If that is wrong, players must use the tray, which is one more click.
- Ruling already taken here: the "graphics module loaded" check from spec §8.2 is replaced by `on_nvidia_graphics` (pid is in NVML's graphics process list). That list only contains processes that use the GPU for 3D, and it avoids reading the game's module list. If this is wrong, a windowed non-fullscreen game on the integrated GPU is missed; that's a laptop edge case, and the user can play fullscreen.

- [ ] **Step 1: Write failing tests**:
  - `fullscreen_game_detected_after_10s`: same pid observed at 0, 3000, 6000 and 9000 ms → None. Observed at 10 000 → Some.
  - `browser_fullscreen_ignored`: chrome.exe with covers_monitor → never Some.
  - `never_track_respected`: case-insensitive "Overwatch.exe" in the list.
  - `switching_pid_restarts_timer`: pid A at 0–6000, then pid B at 6000–15 000 → None. B is reported at 16 000.
  - `windowed_non_gpu_app_ignored`: covers_monitor false and on_nvidia_graphics false.
  - `display_name_fallbacks`: three cases.
- [ ] **Step 2:** Run `cargo test -p who-lagged --test detect`. Expected: FAIL (unresolved items).
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the tests. Expected: 6 passed.
- [ ] **Step 5:** Commit `feat(app): game detection logic`.

### Task 4: Settings, storage, finalize, crash recovery

**Files:** create `crates/who-lagged/src/{settings.rs,storage.rs}`, test `crates/who-lagged/tests/storage.rs`.

**Interfaces:**
- Consumes:
  - `wl_core::{analysis::analyze, thresholds::Thresholds, format::read_session, retention::{select_for_deletion, session_dir_name, StoredSession}}`
  - `wl_report::html::{render_html, render_index, IndexEntry}`
  - `CrashSource`
- Produces:
  - `pub struct Settings { pub lang: Option<String> /* "en" | "pt-BR"; None = follow Windows */, pub open_report_on_exit: bool /* true */, pub start_with_windows: bool /* true */, pub never_track: Vec<String> }`, with Default, `load(path) -> Settings` (missing or invalid file → Default, never an error) and `save(&self, path) -> io::Result<()>`.
  - `pub struct Paths { pub root: PathBuf }`:
    - `sessions()`, `settings()`, `index()`
    - `fn new_session_dir(&self, header: &SessionHeader) -> io::Result<PathBuf>`. It names the folder with `session_dir_name(header.local_start_ms(), &header.game.display_name)` and adds `-2`, `-3`… on collision. It creates an empty `recording` lock file inside.
  - `pub fn finalize_session(paths: &Paths, dir: &Path, lang: Lang) -> io::Result<PathBuf>`. It reads `session.wlg`, analyzes, writes `report.html`, deletes `recording`, calls `rebuild_index`, applies retention (50 / 1 GiB) and returns the report path.
  - `pub fn rebuild_index(paths: &Paths, lang: Lang) -> io::Result<()>`. It builds `IndexEntry`s by reading each session, and skips unreadable ones.
  - `pub fn recover_unfinished(paths: &Paths, crashes: &mut dyn CrashSource, lang: Lang) -> io::Result<Vec<PathBuf>>`:
    - It finds every session dir that still has `recording`.
    - If `crashes.crashes_between(exe, last_record_unix_ms, now)` contains `PcCrash`, it appends a `Marker{Crash(PcCrash)}` at the last record time. It does this by re-writing the readable records into a new `session.wlg` with the marker added, because the damaged tail can't be appended to.
    - Then it finalizes.
- Note: the index needs each session's start time and duration. Reading every session on every finalize is fine (≤ 50 files, after play).

- [ ] **Step 1: Write failing tests** (temp dir under `std::env::temp_dir()` plus a unique name, removed at the end):
  - `settings_roundtrip_and_bad_file_defaults`
  - `finalize_writes_report_and_index`: a synth `gpu-thermal` session saved via `new_session_dir`. After finalize, `report.html` and `index.html` exist and `recording` is gone.
  - `recover_unfinished_adds_pc_crash` (Review Focus 5): a session with `recording`, a truncated tail (last 7 bytes cut off) and `FakeCrashes(vec![(t, PcCrash)])`. The recovered report's analysis has `verdict.crash` of kind PcCrash.
  - `recover_without_crash_event_just_finalizes`: no PcCrash marker, and a report exists.
  - `retention_keeps_50`: 52 tiny sessions. After finalize, 50 dirs remain and the newest is present.
  - `dir_name_collision_gets_suffix`
- [ ] **Step 2:** `cargo test -p who-lagged --test storage`. Expected: FAIL.
- [ ] **Step 3:** Implement. `toml` is a dependency of `who-lagged` only.
- [ ] **Step 4:** Run the tests. Expected: 6 passed.
- [ ] **Step 5:** Commit `feat(app): settings, storage, finalize and crash recovery`.

### Task 5: PresentMon child-process frame source

**Files:** modify `crates/wl-collect/src/presentmon.rs`, test `crates/wl-collect/tests/presentmon_source.rs`.

**Interfaces:**
- Produces:
  - `pub fn presentmon_args(pid: u32) -> Vec<String>` returns exactly `["--process_id", pid, "--output_stdout", "--terminate_on_proc_exit", "--no_console_stats", "--stop_existing_session", "--session_name", "WhoLagged"]`. These are the flags confirmed in Lucas's 2.6.1 `--help`.
  - `pub struct PresentMonSource`:
    - `fn spawn(cmd: std::process::Command, offset_ms: f64) -> io::Result<Self>`. It pipes stdout and starts a reader thread that parses lines and sends `Vec<FrameRec>` batches of ≤ 256 over `std::sync::mpsc` (flushing at least every 250 ms).
    - `impl FrameSource`. `drain` returns `Err(Stopped(stderr tail))` once the child has exited and the channel is empty. `stop` kills the child and joins the thread.
  - `#[cfg(windows)] pub fn presentmon_command(exe: &Path, pid: u32) -> Command` sets `CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS` via `CommandExt::creation_flags`.
  - `offset_ms` is session-clock ms at spawn time. PresentMon's `TimeInMs` counts from its own start. Ruling: the PresentMon startup delay is about 100 ms of skew, which is acceptable against the −3 s…+1 s telemetry window.

- [ ] **Step 1: Write failing tests** (Unix-only via `#[cfg(unix)]`, they use `cat`):
  - `spawned_cat_streams_fixture`: `Command::new("cat").arg(fixture)`. Drain until `Err(Stopped)` within 5 s. Get ≥ 1990 frames in order.
  - `missing_exe_is_spawn_error`: `Command::new("/nonexistent/presentmon")` → `spawn` is `Err`.
  - `stop_kills_long_running_child`: `Command::new("sleep").arg("30")`. `stop()` returns in < 2 s.
  - `args_are_exact`: a `presentmon_args(1234)` equality test (all platforms).
- [ ] **Step 2:** Run `cargo test -p wl-collect --test presentmon_source`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the tests. Expected: 4 passed.
- [ ] **Step 5:** Commit `feat(collect): PresentMon child-process frame source`.

### Task 6: NVML telemetry and GPU specs (Windows)

**Files:** create `crates/wl-collect/src/win/{mod.rs,nvml.rs}`.

**Interfaces:**
- Produces:
  - `pub struct NvmlGpu`:
    - `fn open() -> Option<NvmlGpu>`. It returns None when `nvml.dll` is missing or there is no device.
    - `fn specs(&self) -> GpuSpecs`
    - `fn sample(&mut self, game_pid: u32) -> Option<GpuSample>`
    - `fn graphics_pids(&self) -> Vec<u32>`. Task 10's probe uses it.
- Device choice: with more than one device, use the one whose `running_graphics_processes` contains the game; otherwise use device 0.
- Fields (nvml-wrapper 0.13 names):
  - `utilization_rates()`: gpu and memory
  - `memory_info()`: used, total
  - `temperature(Gpu)`
  - `clock_info(Graphics/Memory)`
  - `power_usage()` (mW→W)
  - `enforced_power_limit()`
  - `fan_speed(0)`: None if it errors
  - `current_throttle_reasons()`: raw bits into `ThrottleFlags`
  - `current_pcie_link_gen/width()`: specs only
  - `game_on_this_gpu = Some(pids contains game_pid)`
- Every individual NVML call that fails gives that field 0/None. It never panics and never fails the whole sample.
- Cost note: open NVML once per session and keep the `Device`. Don't call `Nvml::init` per sample.

- [ ] **Step 1:** Implement (no Mac test is possible). Keep everything in `win/`, gated by `#[cfg(windows)] mod win;` in lib.rs.
- [ ] **Step 2:** Run `cargo xwin build -p wl-collect --target x86_64-pc-windows-msvc`. Expected: success with no warnings.
- [ ] **Step 3:** Run `cargo test --workspace` on the Mac. Expected: green, since the Windows code isn't compiled.
- [ ] **Step 4:** Commit `feat(collect): NVML GPU telemetry`.

### Task 7: PDH system telemetry, self usage, system specs (Windows)

**Files:** create `crates/wl-collect/src/win/{pdh.rs,specs.rs}`.

**Interfaces:**
- Produces:
  - `pub struct WinTelemetry`:
    - `fn new(game_pid: u32, game_exe_path: &Path, presentmon_pid: Option<u32>, gpu: Option<Arc<Mutex<NvmlGpu>>>) -> WinTelemetry`
    - `impl TelemetrySource`
  - `pub fn system_specs(game_exe_path: &Path, gpu: Option<&NvmlGpu>) -> SystemSpecs`
- Counters, all through `PdhAddEnglishCounterW` (Review Focus 1), in one query collected once per `sample`:
  - `\Processor(_Total)\% Processor Time` → cpu_total_pct
  - `\Processor(*)\% Processor Time` → max over instances except `_Total` → cpu_max_core_pct (via `PdhGetFormattedCounterArrayW`)
  - `\Processor Information(_Total)\% Processor Performance` → cpu_perf_pct
  - `\Memory\Available MBytes`, `\Memory\Committed Bytes`, `\Memory\Commit Limit`, `\Memory\Pages Input/sec`
  - `\LogicalDisk(<game drive letter>:)\% Idle Time` → disk_active_pct = clamp(100 − idle, 0, 100)
  - `\LogicalDisk(<letter>:)\Avg. Disk Queue Length`
- Process numbers come from `GetProcessMemoryInfo`/`GetProcessTimes`, not PDH:
  - The game's working set, via a `PROCESS_QUERY_LIMITED_INFORMATION` handle.
  - Self CPU % and working set **summed over our process and the PresentMon child**, with CPU % as a share of the whole machine.
- Specs:
  - CPU model: registry `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString`.
  - Cores: `GetLogicalProcessorInformationEx`.
  - RAM: `GlobalMemoryStatusEx`. ram_speed_mhz = None (ruling: avoids WMI).
  - windows_build: `CurrentBuild` + `UBR` from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`.
  - Refresh rate: `EnumDisplaySettingsW(ENUM_CURRENT_SETTINGS).dmDisplayFrequency`.
  - Power plan: `PowerGetActiveScheme` + `PowerReadFriendlyName`.
  - Game drive: `IOCTL_STORAGE_QUERY_PROPERTY` / `StorageDeviceSeekPenaltyProperty` on `\\.\X:`. Seek penalty → Hdd, none → Ssd, error → Unknown.

- [ ] **Step 1:** Implement.
- [ ] **Step 2:** Run `cargo xwin build -p wl-collect --target x86_64-pc-windows-msvc`. Expected: success.
- [ ] **Step 3:** Commit `feat(collect): Windows counters and system specs`.

### Task 8: Background-process snapshots (CPU, disk, GPU) and the "another app is using the GPU" finding

Why GPU too: Lucas's stress test is generating AI video while playing, which keeps the GPU at 100% from *another* process. With CPU/disk-only snapshots that session would wrongly read "GPU maxed out, lower your settings". NVML reports per-process GPU use, so we record it and say who took the GPU.

**Files:**
- Create `crates/wl-collect/src/procs.rs` (pure) and `src/win/ntprocs.rs`.
- Modify `crates/wl-collect/src/win/nvml.rs`.
- Modify `crates/wl-core/src/{model.rs,analysis/rules.rs,analysis/verdict.rs,text/*}`.
- Tests: `crates/wl-collect/tests/procs.rs` and `crates/wl-core/tests/background_gpu.rs`.

**Interfaces:**
- wl-core model:
  - `ProcUsage` gains `pub gpu_pct: f32` (share of the NVIDIA GPU's 3D engine, 0 when unknown).
  - `FORMAT_VERSION` becomes 2. There are no v1 files in the wild, so v1 is simply rejected as `UnsupportedVersion`.
  - Update synth, the tests and the fixtures that build `ProcUsage`.
- wl-core analysis:
  - The background-app rule also fires on `gpu_spike = gpu_pct >= 20 && gpu_pct >= 2 × before && gpu_pct > before`.
  - weight += gpu_pct.
  - `Evidence::BackgroundProc` gains `gpu_pct: f32`.
  - New `Finding::BackgroundGpu { name: String, avg_pct: f32 }`: a non-game, non-own process whose mean `gpu_pct` over the snapshots it appears in is ≥ 20, and which appears in ≥ 50% of snapshots. Report the highest one.
  - When that finding exists, the verdict's `GpuMaxedOut` advice is replaced: `build_verdict` ranks `BackgroundApp` instead of `GpuMaxedOut` for events where GPU util ≥ 95%, with the finding's process as evidence.
  - Text in EN/PT: "{name} used about {avg}% of your GPU while you played."
- wl-collect:
  - `pub struct ProcCounters { pub pid: u32, pub name: String, pub cpu_100ns: u64, pub io_bytes: u64 }`
  - `pub fn top_procs(prev: &[ProcCounters], cur: &[ProcCounters], gpu: &[(u32, f32)], dt_ms: f64, logical_cores: u32, exclude_pids: &[u32]) -> Vec<ProcUsage>`:
    - CPU % of the whole machine = Δcpu_100ns / (dt_ms × 10 000 × cores) × 100.
    - disk MB/s = Δio_bytes / dt_s / 1 048 576.
    - gpu_pct comes from `gpu` by pid, else 0.
    - It keeps the top 5 each by CPU, disk and GPU, deduplicated and sorted by CPU descending.
    - It skips pid 0, pids missing from `prev`, and pids in `exclude_pids`.
  - `NvmlGpu::process_gpu_pct(&mut self) -> Vec<(u32, f32)>`: `process_utilization_stats(last_seen_timestamp)`, taking the max `sm_util` per pid over the returned samples, then storing the newest timestamp for the next call. It returns an empty Vec on error.
  - `#[cfg(windows)] pub struct NtProcessSource`: `new(exclude_pids: Vec<u32>, gpu: Option<Arc<Mutex<NvmlGpu>>>)` and `impl ProcessSource`.
    - It makes one `NtQuerySystemInformation(SystemProcessInformation)` call per snapshot into a reused buffer, which grows on `STATUS_INFO_LENGTH_MISMATCH`.
    - cpu = KernelTime + UserTime. io = ReadTransferCount + WriteTransferCount.
    - It never opens a process handle.
    - The NVML handle is shared with `WinTelemetry` (Task 7 takes the same `Arc<Mutex<NvmlGpu>>`).

- [ ] **Step 1: Write failing tests**:
  - `procs.rs`:
    - `cpu_share_of_machine`: 8 cores, dt 5000 ms, Δcpu = 20 000 000 → 5.0%.
    - `disk_rate`: 50 MiB over 5 s → 10.0.
    - `gpu_pct_joined_by_pid`
    - `excluded_and_new_pids_skipped`
    - `at_most_fifteen_entries_dedup`
  - `background_gpu.rs`:
    - `constant_ai_generator_is_named`: a synth session where every snapshot has `{"comfyui.exe", gpu_pct 80}` and GPU util is 99% throughout, with stutters. The findings contain `BackgroundGpu{name:"comfyui.exe", ..}` and the top culprit is `BackgroundApp`, not `GpuMaxedOut`.
    - `gpu_spike_blames_background_app`: a process jumps from 0 to 60% GPU at a stutter → BackgroundApp evidence includes gpu_pct 60.
    - `v1_file_rejected`: a file with version 1 → `UnsupportedVersion`.
- [ ] **Step 2:** Run `cargo test -p wl-collect --test procs` and `cargo test -p wl-core --test background_gpu`. Expected: FAIL.
- [ ] **Step 3:** Implement. Update the insta snapshots that change only through the new field (review each diff and accept them with `cargo insta accept` only if they show nothing but `gpu_pct`).
- [ ] **Step 4:** Run `cargo test --workspace` (green) and `cargo xwin build -p wl-collect --target x86_64-pc-windows-msvc` (success).
- [ ] **Step 5:** Commit `feat: background GPU users in snapshots and verdict`.

### Task 9: Crash signals from the Windows event log

**Files:** create `crates/wl-collect/src/crash.rs` (pure) and `src/win/eventlog.rs`; test `crates/wl-collect/tests/crash.rs`.

**Interfaces:**
- Produces:
  - `pub struct EventRecord { pub channel: String, pub provider: String, pub event_id: u32, pub unix_ms: i64, pub data: Vec<String> /* EventData values */ }`
  - `pub fn classify_event(e: &EventRecord, game_exe: &str) -> Option<CrashKind>`:
    - Application, provider `Application Error`, id 1000, `data[0]` equal to game_exe (case-insensitive) → `GameCrash { exception_code }`, parsed from the hex `data` value at index 6 ("0xc0000005" or "c0000005"), else None.
    - Application, `Windows Error Reporting`, id 1001, with any `data` element equal to game_exe and `data[2]` in {"APPCRASH", "BEX", "BEX64", "AppHangB1"} → `GameCrash { exception_code: None }`.
    - System, provider `Display`, id 4101 → `DriverReset`. Provider `nvlddmkm`, ids 13 or 153 → `DriverReset`.
    - System, provider `Microsoft-Windows-WHEA-Logger` with any id → `HardwareError`.
    - System, `Microsoft-Windows-Kernel-Power`, id 41 → `PcCrash`. Provider `Microsoft-Windows-WER-SystemErrorReporting` (BugCheck), id 1001 → `PcCrash`.
  - `pub fn dedupe_crashes(v: Vec<(i64, CrashKind)>) -> Vec<(i64, CrashKind)>`: the same kind within 10 s collapses to the first one. 1000 and 1001 for the same crash give one entry.
  - `#[cfg(windows)] pub struct EventLogCrashes` with `impl CrashSource`. It uses `EvtQuery` on `Application` and `System` with an XPath time filter on `TimeCreated[@SystemTime>=…]` and `EvtRender(EvtRenderEventXml)`, then pulls provider, id, time and the `<Data>` values with a small string scan, not an XML crate. Events are returned sorted by time.
- `Recorder::finish`'s caller (Task 10) queries `[session start, now + 2 s]` after the game exits, waits 3 s first so WER can write, and adds each result as a `Marker{Crash}` at its session-clock time before finalizing.

- [ ] **Step 1: Write failing tests**:
  - `app_error_1000_is_game_crash_with_code`
  - `app_error_for_other_exe_ignored`
  - `wer_1001_appcrash_is_game_crash`
  - `display_4101_is_driver_reset`
  - `kernel_power_41_is_pc_crash`
  - `whea_is_hardware_error`
  - `dedupe_merges_1000_and_1001`
- [ ] **Step 2:** Run `cargo test -p wl-collect --test crash`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the tests. Expected: 7 passed. Then run `cargo xwin build -p wl-collect --target x86_64-pc-windows-msvc` and expect success.
- [ ] **Step 5:** Commit `feat(collect): crash signals from the event log`.

### Task 10: Tray app, game probe, autostart, wiring

**Files:**
- Create `crates/who-lagged/build.rs`, `src/autostart.rs` and `src/win/{mod.rs,app.rs,tray.rs,probe.rs}`.
- Modify `crates/wl-core/src/text/{mod.rs,en.rs,pt_br.rs}`.
- Tests: `crates/who-lagged/tests/autostart.rs`, and the existing `wl-core` all-keys test.

**Interfaces:**
- Consumes: everything above.
- Produces:
  - Text keys: `TrayIdle` ("Waiting for a game"), `TrayRecording` ("Recording {game}: {mm:ss}"; the placeholder is filled by `tray_status(lang, state, game, secs) -> String`), `TrayPausedStatus`, `TrayPause`, `TrayResume`, `TrayOpenLast`, `TrayHistory`, `TrayStartWithWindows`, `TrayLanguage`, `TrayLangAuto`, `TrayNeverTrack` ("Don't track this game"), `TrayOpenFolder`, `TrayAbout`, `TrayQuit`, `AlreadyRunning`, `AnalyzingToast`. Each has pt-BR text.
  - `pub fn schtasks_create_args(exe: &Path) -> Vec<String>` returns `["/Create", "/TN", "Who Lagged", "/TR", "\"<exe>\"", "/SC", "ONLOGON", "/RL", "HIGHEST", "/F"]`, and `schtasks_delete_args()` returns `["/Delete", "/TN", "Who Lagged", "/F"]`. `#[cfg(windows)] fn set_autostart(on: bool) -> io::Result<()>` runs `schtasks.exe` hidden.
  - `build.rs` embeds a manifest with `requireAdministrator` and PerMonitorV2 DPI, only when the target is Windows.
- App behaviour (`win/app.rs`):
  - Single instance via the named mutex `Local\WhoLaggedSingleInstance`. A second launch shows `AlreadyRunning` and exits.
  - `SetPriorityClass(BELOW_NORMAL)`.
  - At startup: `recover_unfinished`. On first run, apply `start_with_windows`.
  - A message-only window has one `SetTimer` at 1000 ms. Each tick:
    - While recording: `recorder.tick`, and a check of the game handle with `WaitForSingleObject(h, 0)`.
    - Every 3rd tick while idle: the probe plus `GameWatcher::observe`.
  - **No other periodic work.**
  - When a game is detected:
    - Build the header (local offset from `GetTimeZoneInformation`/`GetDynamicTimeZoneInformation` bias, as `utc_offset_min = -bias`) and the specs.
    - Call `new_session_dir`, spawn PresentMon from the exe's own folder, build `WinTelemetry` and `NtProcessSource` (excluding our own pid and PresentMon's), then `Recorder::start`.
    - If `PresentMon.exe` is missing, record without frames (Review Focus 2).
  - When the game exits: `GetExitCodeProcess` → `finish`, then the crash query (Task 9). Then, on a below-normal background thread, `finalize_session`, which opens the report with `ShellExecuteW` if `open_report_on_exit`.
  - Pause/Resume, "Don't track this game" (adds to `never_track`, saves, stops and finalizes the current session), Language (Auto/English/Português) and Start with Windows are all written to settings immediately.
  - Lang = settings.lang, or else `Lang::from_windows_locale(GetUserDefaultLocaleName)`.
- `win/probe.rs`: `fn foreground_window_info(nvml_pids: &[u32]) -> Option<WindowInfo>`:
  - `GetForegroundWindow` → `GetWindowThreadProcessId`.
  - `QueryFullProcessImageNameW` with a limited-information handle.
  - `covers_monitor` = `GetWindowRect` ⊇ `MonitorFromWindow` → `GetMonitorInfoW.rcMonitor`.
  - FileDescription comes from `GetFileVersionInfoW` + `VerQueryValueW` (`\VarFileInfo\Translation`, then `\StringFileInfo\<lang><cp>\FileDescription`), read only once a pid has become a candidate, not every poll.
  - NVML graphics pids are fetched only when the foreground window does not cover a monitor.
- `win/tray.rs`:
  - Icons are drawn at runtime as a 16×16 filled circle: grey `#8A8F98` when idle, green `#2EB872` when recording, amber `#F2B33D` when paused. They are built via `CreateIconIndirect`, with no asset files.
  - The tooltip is the status line.
  - The menu is rebuilt on each right-click from the current state.

- [ ] **Step 1: Write failing tests**:
  - `schtasks_args_exact`
  - `schtasks_path_with_spaces_quoted`
  - In wl-core, the existing all-keys-in-both-languages test covers the new keys once they're added to `keys!`. Add `tray_status_formats_minutes`: `tray_status(Lang::En, Recording, "Overwatch", 125)` == "Recording Overwatch: 02:05".
- [ ] **Step 2:** Run `cargo test -p who-lagged --test autostart` and `cargo test -p wl-core`. Expected: FAIL.
- [ ] **Step 3:** Implement the text keys, autostart, build.rs and the `win/` modules.
- [ ] **Step 4:** Run `cargo test --workspace` (green) and `cargo xwin build --release --target x86_64-pc-windows-msvc` (success). Record the size of `who-lagged.exe` in the ledger.
- [ ] **Step 5:** Commit `feat(app): tray app, game probe and autostart`.

### Task 11: Packaging, READMEs, Windows test checklist

**Files:**
- Create `scripts/package.sh`, `docs/windows-test-checklist.md`, `README.pt-BR.md` and `THIRD_PARTY_LICENSES.md`.
- Modify `README.md` and `.gitignore` (`/dist`).

**Interfaces:**
- `scripts/package.sh <path-to-PresentMon-2.6.1-x64.exe>`:
  - Runs `cargo xwin build --release --target x86_64-pc-windows-msvc -p who-lagged`.
  - Stages `who-lagged.exe`, `PresentMon.exe` (renamed), `LICENSE`, `PresentMon-LICENSE.txt`, `THIRD_PARTY_LICENSES.md`, `README.md` and `README.pt-BR.md` into `dist/WhoLagged-<version>-win64/`, then zips it.
  - Exits non-zero if the PresentMon path is missing. Lucas supplies the exe; the script does not download it.
- PresentMon licence: the executor fetches the LICENSE text from the GameTechDev/PresentMon repo at tag v2.6.1. It is MIT; confirm before bundling and stop if it isn't. The text is saved as `licenses/PresentMon-LICENSE.txt`.
- `THIRD_PARTY_LICENSES.md` lists each crate in `cargo tree -p who-lagged --target x86_64-pc-windows-msvc -e normal --prefix none` with its licence from `cargo metadata`, generated by a small `scripts/third-party.sh`.
- READMEs (EN/PT) cover:
  - What it does.
  - Download, unzip and run, with one UAC prompt.
  - The SmartScreen "More info → Run anyway" note while unsigned.
  - It never touches the game process, which is why it's anti-cheat safe.
  - Nothing is uploaded.
  - Where reports live.
  - How to uninstall: untick Start with Windows, quit, delete the folder and `%LOCALAPPDATA%\WhoLagged`.
- `docs/windows-test-checklist.md`, for Lucas, with checkboxes:
  1. First run: UAC once; tray icon grey; Task Scheduler shows "Who Lagged".
  2. Reboot → app is running without a UAC prompt.
  3. Overwatch: icon turns green within about 10 s of reaching the menu; the tooltip shows the timer; alt-tab keeps recording.
  4. Pause 30 s → icon amber; Resume → green; the report greys out that range.
  5. Quit Overwatch normally → the report opens within about 10 s; no crash section.
  6. Kill the game in Task Manager → the report still opens.
  7. Phantom Blade Zero 30 min with Task Manager "Details" columns CPU + Memory for who-lagged.exe and PresentMon.exe. Note the averages; the report's self-usage line must agree within 0.5 pp and must be < 1% CPU and < 40 MB.
  8. Constrained pass: game affinity at 4 cores plus a browser playing video. Repeat step 7 for 15 min.
  9. Set Windows display language to Português → the tray menu and report are in pt-BR, and CPU/RAM/disk charts have data (Review Focus 1).
  10. Rename `PresentMon.exe` → the session still records and the report says not enough frame data (Review Focus 2).
  11. Pull the power or force a reset during a session → on next boot the report shows "Your PC crashed" (Review Focus 5).
  12. Stress test: play while generating AI video on the GPU for 10 min → the report names the generator app ("… used about N% of your GPU") instead of telling you to lower settings.
  13. Send `%LOCALAPPDATA%\WhoLagged\sessions\*\session.wlg` from steps 7, 8 and 12 back for replay tuning.

- [ ] **Step 1:** Write the scripts and docs.
- [ ] **Step 2:** Run `scripts/package.sh` without an argument. Expected: usage message and exit code 2. Run it with a dummy file. Expected: the zip is produced and `unzip -l` lists all 7 files.
- [ ] **Step 3:** Run `cargo test --workspace`. Expected: green.
- [ ] **Step 4:** Commit `chore: packaging, READMEs and Windows test checklist`.
