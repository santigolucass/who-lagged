# Who Lagged? — Design

Date: 2026-12-11 · Owner: Lucas · Status: ready for approval

## 1. Intent and why

Gamers on ordinary or low-end Windows PCs get stutters, FPS drops and crashes and have no idea why. Existing tools (MSI Afterburner, HWiNFO, PresentMon, FrameView) show numbers, but leave the player to work out which number matters.

Who Lagged? is a free tool, shared with other gamers, that sits in the tray, notices when a game runs, records the game's frame times together with what the hardware was doing, and after the session shows a report that says in plain words what most likely caused the problems ("GPU overheating", "RAM full, Windows swapping to disk", "Chrome using 40% CPU").

Because it runs next to the game, often on weak PCs with other heavy apps open, **it must never add lag itself**. That constraint overrides every other preference in this document.

## 2. Goals

1. Detect the running game automatically, with no setup.
2. Record per-frame timing of the game and hardware telemetry for the whole session, with negligible overhead.
3. Detect problems: stutters (single long frames), low-FPS periods, crashes (game crash, GPU driver reset, whole-PC crash).
4. For each problem, compare what the hardware was doing then against the session's normal state and name the likely culprit, with a confidence level.
5. After the session, open an easy-to-read report: a verdict up top in plain words, a timeline, expandable advanced details.
6. A **Copy for AI** button that copies the diagnosis plus a ready-made prompt, so a player can paste it into ChatGPT/Claude and ask follow-up questions.
7. Play/pause recording at any time from the tray.
8. History of past session reports.

## 3. Non-goals (v1)

- AMD or Intel GPUs (NVIDIA only; other GPUs: app still works, GPU section says "unsupported GPU").
- Live in-game overlay or alerts during play.
- CPU temperature via kernel drivers (see Constraints).
- Uploading anything; accounts; cloud; telemetry about our users.
- Automatically fixing things (changing settings, killing processes).
- macOS/Linux.

## 4. Anti-goals (failure even if it "works")

- The app itself causes stutters or measurable FPS loss.
- Injecting into game processes or anything that can trip anti-cheat (EAC, BattlEye, Vanguard).
- Antivirus flags (shipping a known-vulnerable driver, suspicious behaviour).
- Stating a culprit with false certainty when evidence is weak. Every verdict says "likely" and shows a confidence; "not enough evidence" is an allowed answer.
- A report only an enthusiast can read.

## 5. Constraints

- **Overhead budget** (on a 4-core/8-thread PC, measured over a 30-minute session):
  - Whole app including the bundled PresentMon process: average < 1% total CPU, no single sample burst > 5% of one core lasting > 100 ms during play.
  - Memory: < 40 MB working set total (our process target < 15 MB).
  - Disk: writes batched, at most one flush every 5 s; a 1-hour session's raw data < 50 MB.
  - No work on the game's thread/process, no high-priority threads; our threads run at below-normal priority.
  - The app measures its own CPU/RAM during each session and prints it in the report ("Who Lagged? used 0.4% CPU and 22 MB"). This proves the budget to users and to us.
- **Windows 10 (22H2) and Windows 11, x64 only.**
- **Admin rights:** frame capture via ETW needs administrator (or membership in "Performance Log Users"). The app runs elevated, started at logon via a Task Scheduler task with "run with highest privileges", so the user sees one UAC prompt at install/first run, not on every boot.
- **CPU temperature:** the usual driver (WinRing0) is flagged by Microsoft Defender as `VulnerableDriver:WinNT/Winring0` since 2025. We ship no kernel driver. CPU thermal/power throttling is inferred from Windows counters instead (`Processor Information\% Processor Performance` dropping under load, vs. `% of Maximum Frequency`). GPU temps come from NVIDIA's NVML.
- **Development:** code is written on a Mac; the app is built for and run on Windows. Lucas has a Windows PC for running builds and real-game tests. Everything that is not Windows-specific must be testable on the Mac.

## 6. Approaches considered

| Approach | Trade-off | Decision |
|---|---|---|
| **Rust** native exe, HTML reports | Smallest RAM/CPU (no runtime, no GC pauses); slower to write; analysis logic testable cross-platform | **Picked by Lucas** |
| C# / .NET | Fastest to write, mature Windows libraries (TraceEvent), nice native UI; runtime adds ~40–80 MB RAM and GC pauses | Rejected: conflicts with the overhead constraint |
| C++ | Lightest possible; slow and error-prone | Rejected |
| Electron/Tauri-style UI always running | Hundreds of MB / a WebView running during play | Rejected |

Frame capture: **bundle Intel's open-source PresentMon console application** (GameTechDev/PresentMon) and run it as a child process streaming CSV to stdout, rather than writing our own ETW consumer. It already handles DX9–12, Vulkan, OpenGL and the various flip/present modes correctly. Builder must confirm its licence (believed MIT) permits redistribution and include its licence notice. A native ETW consumer is a possible v2 optimization if PresentMon's overhead turns out too high.

## 7. Decisions made with Lucas

- Free, shared with other gamers → setup must be one step and the report must make sense to non-technical players.
- Verdict shown **after** the session, not during play.
- Game detected automatically; player can **pause/resume** recording at any time.
- Report: easy summary first, **advanced diagnosis available**, **Copy for AI** button (diagnosis + prompt).
- **NVIDIA only** for v1.
- **Rust.**
- **English and Portuguese (pt-BR)** in v1. Language follows the Windows display language (Portuguese → pt-BR, anything else → English) and can be switched in the tray menu. The Copy-for-AI prompt is written in the report's language.
- **Open source** (MIT licence), public GitHub repo. Creating the repo, CI (GitHub Actions Windows build) and free code signing (SignPath Foundation) happen when Lucas gives the go-ahead for the remote; until then builds are cross-compiled on the Mac.
- **Test bench:** Lucas's PC with an RTX 5070-class card. Test games: Overwatch (has its own anti-cheat, proves we don't trip it) and Phantom Blade Zero (heavy). Because this PC is strong, the overhead check also runs a constrained pass (game and Who Lagged? limited to 4 cores via affinity, background load from a browser with video) to approximate a low-end PC; a real low-end PC test is welcome before public release.

## 8. The design

### 8.1 Runtime shape

One Rust executable, `who-lagged.exe`, plus bundled `PresentMon.exe`.

States:

```
Idle ──(game detected)──▶ Recording ──(game exits)──▶ Analyzing ──▶ Report opened ──▶ Idle
  ▲                          │  ▲
  │                     pause│  │resume
  └──────────────────── Paused ─┘   (paused time is marked in the report)
```

- **Idle:** only a game watcher runs, polling every 3 s at below-normal priority (cost ≈ zero). PresentMon is *not* running.
- **Recording:** PresentMon started targeting the game's PID; telemetry sampler running; data streamed to disk.
- **Analyzing:** after the game exits, the session file is analyzed and the HTML report written and opened in the default browser. This happens after play, so its cost doesn't matter much, but it still runs at below-normal priority in case the player starts another game.

### 8.2 Game detection

A process is treated as a game when, for ≥ 10 s:
- it owns the foreground window, and
- that window covers a whole monitor (exclusive or borderless fullscreen) **or** the process has a D3D/Vulkan/OpenGL module loaded and NVML reports it as a GPU graphics process (`nvmlDeviceGetGraphicsRunningProcesses`),
- and it is not on a built-in ignore list (explorer, dwm, browsers, video players, Discord, OBS, launchers like Steam/Epic UI, etc.).

Display name: the exe's `FileDescription` version resource, falling back to window title, then exe name. Users can add an exe to "never track" from the report or tray.

One game per session. If a second game starts while recording, it is ignored until the first ends.

### 8.3 What is recorded

**Per frame (PresentMon, for the game PID only):** timestamp, frame time (`MsBetweenPresents` or the 2.x equivalent), display-change time, GPU busy time, CPU busy/wait if available, present mode, dropped flag. Builder maps the exact column names of the bundled PresentMon version.

**Telemetry, sampled every 1 s:**

| Source | Values |
|---|---|
| NVML | GPU util %, memory-controller util %, VRAM used/total, GPU temp, core and memory clocks, power draw and power limit, fan %, **clock-throttle reasons bitmask** (thermal, power cap, HW slowdown, etc.), PCIe link gen/width (once per session) |
| Windows (PDH or NT APIs) | total CPU %, per-logical-core % (we store max core and the game's main-thread-ish busiest core), `% Processor Performance`, RAM available, commit charge vs limit, hard page faults/s (`Memory\Pages Input/sec`), game drive % active time and queue length, game process working set and private bytes |

**Every 5 s:** top 5 non-game processes by CPU and by disk I/O (one `NtQuerySystemInformation` snapshot diffed against the last). This is how we catch "background app" culprits.

**Once per session:** system specs (CPU model, cores, RAM size/speed, GPU model, driver version, Windows build, display refresh rate, power plan, whether the game is on an HDD or SSD).

**Crash signals (checked at session end and at app start):**
- Game exit code non-zero / exception code (from process handle).
- Windows Event Log: Application Error (event 1000) / WER (1001) for the game's exe; display driver reset (`nvlddmkm` / Display event 4101); WHEA hardware errors.
- Whole-PC crash: on next app start, an unfinished session file + `Kernel-Power 41` / BugCheck event → session marked "PC crashed".

### 8.4 Storage (survives crashes)

`%LOCALAPPDATA%\WhoLagged\`
- `sessions\<yyyy-mm-dd_hhmm>_<game>\session.wlg` — append-only binary (frames + samples + events, length-prefixed records, compact encoding such as postcard). Flushed every 5 s, so a crash loses at most 5 s.
- `sessions\…\report.html` — the generated report.
- `index.html` — history list.
- `settings.toml`.
- Retention: keep the last 50 sessions or 1 GB, whichever comes first; oldest deleted.

### 8.5 Analysis (platform-neutral, pure Rust)

1. **Baseline:** session median frame time and per-metric medians, computed over non-paused, non-loading periods (first 30 s and any menu/loading periods with very low or uncapped FPS are excluded heuristically).
2. **Stutter:** a frame whose time > max(2.5 × rolling 2 s median, rolling median + 20 ms). Consecutive stutter frames within 0.5 s are merged into one event. Severity = time lost vs. median.
3. **Low-FPS period:** rolling 3 s average FPS < 70% of session median FPS (or < 30 FPS if the median is ≥ 40), lasting ≥ 3 s.
4. **Crash events:** from 8.3.
5. **Culprit scoring per event:** each rule looks at the telemetry window around the event (−3 s…+1 s) versus the baseline and returns a score 0–1 plus evidence strings. Initial rules:

| Culprit | Evidence |
|---|---|
| GPU thermal throttling | NVML throttle reason = thermal/HW slowdown, temp high, clock dropped |
| GPU power limit | throttle reason = power cap, power ≈ limit |
| GPU maxed out (settings too high) | GPU util ≥ 95%, no throttle — low-FPS periods mainly |
| VRAM full | VRAM used ≥ 95% of total and rising; often with stutters |
| RAM full / swapping | available RAM < 10% or commit near limit, hard page faults spike |
| Disk bottleneck (loading/streaming) | game drive active ≥ 90% or queue high; especially on HDD |
| CPU bottleneck | busiest core ≥ 95% or total CPU ≥ 90%, GPU util well below 90% |
| CPU throttling | `% Processor Performance` drop under load |
| Background app | a non-game process's CPU or disk spiked at the event |
| Game on the built-in GPU (laptops) | NVIDIA GPU present but the game PID is not in NVML's graphics process list and NVIDIA util stays low: the game is running on the weaker integrated graphics. Reported as a session-level finding with how to switch it (Windows Graphics settings / NVIDIA Control Panel) |
| Driver reset / hardware error | 4101 or WHEA event near the time |
| Unknown | no rule ≥ 0.4 → "no clear hardware cause" (shader compilation and game engine issues are typical; we say so) |

6. **Session verdict:** culprits ranked by total time lost to the events they explain (weighted by score). Confidence: High (≥ 60% of lost time explained by one culprit with score ≥ 0.7), Medium, Low.
7. **Plain-language text:** each culprit has a template: what happened, why it causes lag, what the player can try (e.g. "clean the GPU fans / check airflow", "lower texture quality", "close Chrome while playing", "move the game to the SSD"). Advice is suggestions, never automatic actions.

All thresholds live in one config struct so they can be tuned from real recordings.

### 8.6 Report

Self-contained HTML file (inline CSS/JS/SVG, data embedded as JSON, no network access, no CDN). Opens automatically in the default browser when the game exits (setting, default on), and is always available from the tray and history page.

```
Cyberpunk 2077 · Dec 11, 21:04 · 1h 12m · avg 58 FPS · 1% low 21 FPS
Verdict: GPU overheating (likely, high confidence)
  11 of 14 stutters happened when the GPU hit 84°C and slowed its clock.
  What you can try: …
[ FPS timeline with stutter/low-FPS/crash markers; paused ranges greyed ]
Other things we noticed: VRAM nearly full during 2 drops (medium)
▸ Advanced details: per-event table (time, frame time, culprit, evidence),
  charts for GPU temp/clocks, CPU, RAM, disk, VRAM; system specs;
  Who Lagged?'s own CPU/RAM use
[ Copy for AI ]
```

**Copy for AI** copies Markdown text: a short prompt ("You are a PC gaming performance expert. Here is a diagnosis from Who Lagged?… explain the likely cause and give step-by-step fixes, ask me questions if needed"), system specs, session summary, verdict with evidence, top 20 events with hardware readings, and the session's metric summary. Kept under ~6,000 characters so it pastes cleanly into any chat.

### 8.7 Tray app

Icon states: idle (grey), recording (green), paused (yellow). Menu: status line ("Recording Cyberpunk 2077 — 00:42"), Pause/Resume, Open last report, Report history, Start with Windows (on by default), Settings folder, About, Quit. Pause has no global hotkey in v1.

### 8.8 Install and distribution

v1: a zip with `who-lagged.exe`, `PresentMon.exe`, licences (ours MIT, PresentMon's, third-party crates), README in English and Portuguese. First run asks for admin once and creates the logon scheduled task. Released on the public GitHub repo's Releases page. Until signing via SignPath Foundation is approved, the unsigned exe shows a SmartScreen warning (README explains it). A proper installer is deferred.

### 8.9 Code structure

Cargo workspace:
- `wl-core` — data model, session file format (read/write), analysis, verdict, text templates. **No Windows dependencies; fully unit-tested on Mac.**
- `wl-report` — HTML report + Copy-for-AI text generation from an analysis result. Cross-platform, snapshot-tested.
- `wl-collect` — Windows-only collectors behind traits (`FrameSource`, `TelemetrySource`, `ProcessSource`, `CrashSource`) with fake implementations for tests.
- `who-lagged` — the app: tray, game watcher, state machine, storage, scheduling. Windows-only.
- `wl-replay` — CLI: `wl-replay session.wlg` → report.html. Lets recordings from the Windows PC be re-analyzed on the Mac while tuning.

Build: cross-compile from the Mac with `cargo xwin` to `x86_64-pc-windows-msvc`; Lucas copies/pulls and runs on Windows. A GitHub Actions Windows build is a later step (needs a remote repo; ask Lucas first).

### 8.10 Testing

- Unit tests for detection and culprit rules using synthetic sessions (e.g. "GPU temp climbs to 87°C with thermal throttle flag at t=600 s, frame spikes at the same time" → verdict GPU thermal).
- Snapshot tests for report HTML and Copy-for-AI text.
- PresentMon CSV parser tested against captured sample output.
- On Lucas's Windows PC: a manual test checklist (game detected, pause/resume, crash via killing the game, report opens), plus real recordings saved for replay tuning.
- Overhead test: run a 30-minute session and check the self-measured CPU/RAM against the budget in §5.

## 9. Calls made while writing (Claude's, open to correction)

- **Overhead first.** The first implementation step is a spike on Lucas's PC that measures bundled PresentMon's CPU/RAM while a game runs at high FPS. If it alone breaks the §5 budget, a native ETW frame consumer moves into v1 before the rest is built; the budget does not relax.
- **Laptops with Intel/AMD + NVIDIA graphics are in scope.** Game detection's fullscreen path doesn't need NVML; the "game on the built-in GPU" culprit covers the common case where a game runs on the weak chip.
- **Every user-facing string lives in per-language text tables** (verdicts, advice, report labels, tray menu, Copy-for-AI prompt); analysis code emits culprit IDs and numbers, never text. Tests check that both languages have every key.

## 10. Left to the builder

- Exact Rust crates (tray icon, Windows API bindings, NVML wrapper, serialization), within the overhead budget.
- Exact PresentMon version and its CSV column mapping; how to start/stop it cleanly.
- Report visual styling (clean, readable, dark theme friendly).
- Precise ignore list for game detection.
- Initial threshold values beyond those given, to be tuned with real recordings.
