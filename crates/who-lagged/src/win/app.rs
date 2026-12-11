//! The running app: one hidden window, one 1-second timer, a tray icon.
use super::probe::{exited, file_description, foreground_window_info, small_icon_bitmap, top_windows};
use super::tray::{IconColor, Tray, WM_TRAY};
use super::wide;
use crate::autostart::set_autostart;
use crate::detect::{app_list, display_name, AppEntry, GameWatcher, WindowInfo};
use crate::recorder::{RecState, Recorder, Sources};
use crate::settings::Settings;
use crate::storage::{abandon_session_dir, finalize_session, recover_dirs, unfinished_dirs, Paths, SESSION_FILE};
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS};
use windows_sys::Win32::System::Time::{GetDynamicTimeZoneInformation, DYNAMIC_TIME_ZONE_INFORMATION};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use wl_collect::presentmon::{presentmon_command, Clock, PresentMonSource};
use wl_collect::win::eventlog::EventLogCrashes;
use wl_collect::win::ntprocs::NtProcessSource;
use wl_collect::win::nvml::NvmlGpu;
use wl_collect::win::pdh::{own_cpu_mark, WinTelemetry};
use wl_collect::win::specs::system_specs;
use wl_collect::win::util::ProcHandle;
use wl_collect::{CollectError, CrashSource, FrameSource};
use wl_core::format::SessionWriter;
use wl_core::model::{GameInfo, Marker, MarkerKind, Record, SessionHeader, FORMAT_VERSION};
use wl_core::text::{t, tray_status, Key, Lang, TrayState};

const TIMER_ID: usize = 1;
const POLL_EVERY_TICKS: u64 = 3;

// Menu command ids.
const ID_PAUSE: usize = 100;
const ID_OPEN_LAST: usize = 101;
const ID_HISTORY: usize = 102;
const ID_AUTOSTART: usize = 103;
const ID_OPEN_ON_EXIT: usize = 104;
const ID_LANG_AUTO: usize = 105;
const ID_LANG_EN: usize = 106;
const ID_LANG_PT: usize = 107;
const ID_NEVER_TRACK: usize = 108;
const ID_FOLDER: usize = 109;
const ID_ABOUT: usize = 110;
const ID_QUIT: usize = 111;
/// "Record an open app" entries are ID_APP_BASE + their index in `App::apps`.
const ID_APP_BASE: usize = 1000;

/// Used when PresentMon.exe is missing: the session records telemetry only.
struct NoFrames(Option<String>);
impl FrameSource for NoFrames {
    fn drain(&mut self, _out: &mut Vec<wl_core::model::FrameRec>) -> Result<(), CollectError> {
        match self.0.take() {
            Some(why) => Err(CollectError::Stopped(why)),
            None => Ok(()),
        }
    }
    fn stop(&mut self) {}
}

struct Active {
    rec: Recorder<File>,
    dir: PathBuf,
    exe: String,
    name: String,
    game: ProcHandle,
    pid: u32,
    started: Instant,
    started_unix_ms: i64,
}

struct App {
    hwnd: HWND,
    paths: Paths,
    settings: Settings,
    lang: Lang,
    nvml: Option<Arc<Mutex<NvmlGpu>>>,
    watcher: GameWatcher,
    ticks: u64,
    active: Option<Active>,
    last_report: Option<PathBuf>,
    tray: Tray,
    done_tx: Sender<PathBuf>,
    done_rx: Receiver<PathBuf>,
    taskbar_created: u32,
    /// The open apps listed in the last menu shown.
    apps: Vec<AppEntry>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn utc_offset_min() -> i16 {
    let mut tz: DYNAMIC_TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    let id = unsafe { GetDynamicTimeZoneInformation(&mut tz) };
    let bias = tz.Bias + if id == 2 { tz.DaylightBias } else { tz.StandardBias };
    (-bias) as i16
}

fn windows_lang() -> Lang {
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    if id & 0x3ff == 0x16 { Lang::PtBr } else { Lang::En }
}

fn lang_for(s: &Settings) -> Lang {
    s.lang.as_deref().map(Lang::from_windows_locale).unwrap_or_else(windows_lang)
}

/// Opens a file or folder through Explorer so the browser does not inherit our admin rights.
fn open_path(p: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(wl_collect::win::util::windows_dir("explorer.exe")).arg(p).creation_flags(0x0800_0000).spawn();
}

/// Shown from its own thread: a modal box on the UI thread would stall the recording timer.
fn message_box(text: &str) {
    let text = text.to_string();
    std::thread::spawn(move || {
        let (t, c) = (wide(&text), wide("Who Lagged?"));
        unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONINFORMATION) };
    });
}

/// Report-writing threads still running; joined before the process exits.
static PENDING: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());

fn data_root() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("WhoLagged")
}

impl App {
    fn tray_state(&self) -> (IconColor, String) {
        match &self.active {
            None => (IconColor::Idle, tray_status(self.lang, TrayState::Idle, "", 0)),
            Some(a) => {
                let secs = a.started.elapsed().as_secs();
                match a.rec.state() {
                    RecState::Recording => (IconColor::Recording, tray_status(self.lang, TrayState::Recording, &a.name, secs)),
                    RecState::Paused => (IconColor::Paused, tray_status(self.lang, TrayState::Paused, &a.name, secs)),
                }
            }
        }
    }

    fn refresh_tray(&mut self) {
        let (c, tip) = self.tray_state();
        self.tray.set(c, &tip);
    }

    fn tick(&mut self) {
        self.ticks += 1;
        while let Ok(p) = self.done_rx.try_recv() {
            self.last_report = Some(p);
        }
        if let Some(a) = self.active.as_mut() {
            let now = a.started.elapsed().as_secs_f64() * 1000.0;
            let _ = a.rec.tick(now);
            if let Some(code) = exited(&a.game) {
                self.end_session(code);
            }
        } else if self.ticks.is_multiple_of(POLL_EVERY_TICKS) {
            let fg = foreground_window_info(self.nvml.as_ref());
            let now = self.ticks * 1000;
            if let Some(g) = self.watcher.observe(now, fg.as_ref(), &self.settings.never_track) {
                self.start_session(g);
            }
        }
        self.refresh_tray();
    }

    fn start_session(&mut self, mut w: WindowInfo) {
        let Some(game) = ProcHandle::open(w.pid) else { return };
        let cpu_mark = own_cpu_mark();
        w.file_description = file_description(&w.exe_path);
        let name = display_name(&w);
        let exe_path = Path::new(&w.exe_path);
        if let Some(g) = &self.nvml {
            if let Ok(mut g) = g.lock() {
                g.select_for(w.pid);
            }
        }
        let specs = system_specs(exe_path, self.nvml.as_ref().and_then(|g| g.lock().ok()).as_deref());
        let started_unix_ms = unix_ms();
        let header = SessionHeader {
            format_version: FORMAT_VERSION,
            app_version: env!("CARGO_PKG_VERSION").into(),
            game: GameInfo { exe: w.exe.clone(), display_name: name.clone() },
            started_at_unix_ms: started_unix_ms,
            utc_offset_min: utc_offset_min(),
            specs,
        };
        let Ok(dir) = self.paths.new_session_dir(&header) else { return };
        let Ok(file) = File::create(dir.join(SESSION_FILE)) else {
            abandon_session_dir(&dir);
            return;
        };
        let started = Instant::now();
        let qpc = wl_collect::win::util::qpc_now();

        let pm_exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("PresentMon.exe")));
        let mut pm_pid = None;
        let frames: Box<dyn FrameSource> = match pm_exe.filter(|p| p.exists()) {
            Some(p) => match PresentMonSource::spawn(
                presentmon_command(&p, w.pid),
                Clock { spawn_ms: started.elapsed().as_secs_f64() * 1000.0, qpc: Some(qpc) },
            ) {
                Ok(src) => {
                    pm_pid = Some(src.pid());
                    Box::new(src)
                }
                Err(e) => Box::new(NoFrames(Some(format!("PresentMon could not start: {e}")))),
            },
            None => Box::new(NoFrames(Some("PresentMon.exe not found next to who-lagged.exe".into()))),
        };
        let mut exclude = vec![std::process::id(), w.pid];
        exclude.extend(pm_pid);
        let sources = Sources {
            frames,
            telemetry: Box::new(WinTelemetry::new(w.pid, exe_path, pm_pid, self.nvml.clone()).counting_from(cpu_mark)),
            procs: Box::new(NtProcessSource::new(exclude, self.nvml.clone())),
        };
        let Ok(rec) = Recorder::start(file, &header, sources) else {
            // The sources are dropped by now, PresentMon with them; its trace session may remain.
            wl_collect::win::etw::stop_session(wl_collect::win::etw::SESSION_NAME);
            abandon_session_dir(&dir);
            return;
        };
        self.active = Some(Active { rec, dir, pid: w.pid, exe: w.exe, name, game, started, started_unix_ms });
    }

    fn end_session(&mut self, exit_code: Option<i32>) {
        let Some(a) = self.active.take() else { return };
        self.watcher.reset();
        let end_ms = a.started.elapsed().as_secs_f64() * 1000.0;
        let _ = a.rec.finish(end_ms, exit_code);
        // If PresentMon had to be killed, its trace session would outlive it.
        wl_collect::win::etw::stop_session(wl_collect::win::etw::SESSION_NAME);
        let (paths, lang, open, tx) = (self.paths.clone(), self.lang, self.settings.open_report_on_exit, self.done_tx.clone());
        let (dir, exe, start_unix) = (a.dir, a.exe, a.started_unix_ms);
        // Crash events need a moment to reach the event log; analysis is after play anyway.
        let h = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let crashes = EventLogCrashes.crashes_between(&exe, start_unix, unix_ms() + 2000);
            if !crashes.is_empty() {
                if let Ok(f) = OpenOptions::new().append(true).open(dir.join(SESSION_FILE)) {
                    let mut w = SessionWriter::append(f);
                    for (t, kind) in crashes {
                        let t_ms = ((t - start_unix) as f64).clamp(0.0, end_ms);
                        let _ = w.write(&Record::Marker(Marker { t_ms, kind: MarkerKind::Crash(kind) }));
                    }
                    let _ = w.flush();
                }
            }
            if let Ok(report) = finalize_session(&paths, &dir, lang) {
                if open {
                    open_path(&report);
                }
                let _ = tx.send(report);
            }
        });
        if let Ok(mut p) = PENDING.lock() {
            p.retain(|h| !h.is_finished());
            p.push(h);
        }
    }

    /// Windows is logging off or shutting down and will end the process within seconds: save the
    /// recording now. The folder keeps its lock, so the report is made at the next start.
    fn end_for_shutdown(&mut self) {
        let Some(a) = self.active.take() else { return };
        let _ = a.rec.finish_now(a.started.elapsed().as_secs_f64() * 1000.0);
        wl_collect::win::etw::stop_session(wl_collect::win::etw::SESSION_NAME);
    }

    fn toggle_pause(&mut self) {
        if let Some(a) = self.active.as_mut() {
            let now = a.started.elapsed().as_secs_f64() * 1000.0;
            match a.rec.state() {
                RecState::Recording => a.rec.pause(now),
                RecState::Paused => a.rec.resume(now),
            }
        }
    }

    fn save_settings(&mut self) {
        let _ = self.settings.save(&self.paths.settings());
        self.lang = lang_for(&self.settings);
    }

    fn command(&mut self, id: usize) {
        match id {
            ID_PAUSE => self.toggle_pause(),
            ID_OPEN_LAST => match &self.last_report {
                Some(p) => open_path(p),
                None => message_box(t(self.lang, Key::NoReportYet)),
            },
            ID_HISTORY => {
                if self.paths.index().exists() {
                    open_path(&self.paths.index())
                } else {
                    message_box(t(self.lang, Key::NoReportYet))
                }
            }
            ID_AUTOSTART => {
                // Saved only if Windows took the change, so the tick mark tells the truth.
                let want = !self.settings.start_with_windows;
                if set_autostart(want).is_ok() {
                    self.settings.start_with_windows = want;
                    self.save_settings();
                } else {
                    message_box(t(self.lang, Key::AutostartFailed));
                }
            }
            ID_OPEN_ON_EXIT => {
                self.settings.open_report_on_exit = !self.settings.open_report_on_exit;
                self.save_settings();
            }
            ID_LANG_AUTO | ID_LANG_EN | ID_LANG_PT => {
                self.settings.lang = match id {
                    ID_LANG_EN => Some("en".into()),
                    ID_LANG_PT => Some("pt-BR".into()),
                    _ => None,
                };
                self.save_settings();
            }
            ID_NEVER_TRACK => {
                if let Some(a) = &self.active {
                    if !self.settings.never_track.iter().any(|n| n.eq_ignore_ascii_case(&a.exe)) {
                        self.settings.never_track.push(a.exe.clone());
                    }
                    self.save_settings();
                    self.end_session(None);
                }
            }
            ID_FOLDER => open_path(&self.paths.root),
            ID_ABOUT => message_box(&format!("Who Lagged? {}\n\n{}", env!("CARGO_PKG_VERSION"), t(self.lang, Key::AboutText))),
            ID_QUIT => {
                if self.active.is_some() {
                    self.end_session(None);
                }
                // Posted, not called: WM_DESTROY must run after this handler releases the app.
                unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
            }
            id if id >= ID_APP_BASE => {
                if let Some(a) = self.apps.get(id - ID_APP_BASE).cloned() {
                    self.record_app(a);
                }
            }
            _ => {}
        }
        self.refresh_tray();
    }

    /// The player picked an app from the menu: record it now (switching from any current session).
    fn record_app(&mut self, a: AppEntry) {
        if self.active.as_ref().is_some_and(|x| x.pid == a.pid) {
            return;
        }
        if self.active.is_some() {
            self.end_session(None);
        }
        self.watcher.reset();
        self.start_session(WindowInfo {
            pid: a.pid,
            exe: a.exe,
            exe_path: a.exe_path,
            covers_monitor: false,
            on_nvidia_graphics: false,
            gpu_pct: None,
            title: a.title,
            file_description: None,
        });
    }

    fn show_menu(&mut self) {
        let l = self.lang;
        let item = |m: HMENU, id: usize, text: &str, checked: bool, enabled: bool| {
            let w = wide(text);
            let mut f = MF_STRING;
            if checked {
                f |= MF_CHECKED;
            }
            if !enabled {
                f |= MF_GRAYED;
            }
            unsafe { AppendMenuW(m, f, id, w.as_ptr()) };
        };
        unsafe {
            let m = CreatePopupMenu();
            let (_, status) = self.tray_state();
            item(m, 0, &status, false, false);
            AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            if let Some(a) = &self.active {
                let paused = a.rec.state() == RecState::Paused;
                item(m, ID_PAUSE, t(l, if paused { Key::TrayResume } else { Key::TrayPause }), false, true);
                item(m, ID_NEVER_TRACK, t(l, Key::TrayNeverTrack), false, true);
                AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            }
            // Open apps, like Task Manager's "Apps", each with its icon.
            self.apps = app_list(&top_windows(), std::process::id());
            let apps_menu = CreatePopupMenu();
            let mut bitmaps = Vec::new();
            if self.apps.is_empty() {
                item(apps_menu, 0, t(l, Key::TrayNoApps), false, false);
            }
            let current = self.active.as_ref().map(|x| x.pid);
            for (i, a) in self.apps.iter().enumerate() {
                let label = display_name(&WindowInfo {
                    pid: a.pid,
                    exe: a.exe.clone(),
                    exe_path: a.exe_path.clone(),
                    covers_monitor: false,
                    on_nvidia_graphics: false,
                    gpu_pct: None,
                    title: a.title.clone(),
                    file_description: file_description(&a.exe_path),
                });
                let id = ID_APP_BASE + i;
                item(apps_menu, id, &label, current == Some(a.pid), true);
                if let Some(bmp) = small_icon_bitmap(&a.exe_path) {
                    let mut mi: MENUITEMINFOW = std::mem::zeroed();
                    mi.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
                    mi.fMask = MIIM_BITMAP;
                    mi.hbmpItem = bmp;
                    SetMenuItemInfoW(apps_menu, id as u32, 0, &mi);
                    bitmaps.push(bmp);
                }
            }
            let aw = wide(t(l, Key::TrayRecordApp));
            AppendMenuW(m, MF_POPUP, apps_menu as usize, aw.as_ptr());
            AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            item(m, ID_OPEN_LAST, t(l, Key::TrayOpenLast), false, true);
            item(m, ID_HISTORY, t(l, Key::TrayHistory), false, true);
            AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            item(m, ID_AUTOSTART, t(l, Key::TrayStartWithWindows), self.settings.start_with_windows, true);
            item(m, ID_OPEN_ON_EXIT, t(l, Key::TrayOpenReportOnExit), self.settings.open_report_on_exit, true);
            let sub = CreatePopupMenu();
            let cur = self.settings.lang.as_deref();
            item(sub, ID_LANG_AUTO, t(l, Key::TrayLangAuto), cur.is_none(), true);
            item(sub, ID_LANG_EN, "English", cur == Some("en"), true);
            item(sub, ID_LANG_PT, "Português (Brasil)", cur == Some("pt-BR"), true);
            let lw = wide(t(l, Key::TrayLanguage));
            AppendMenuW(m, MF_POPUP, sub as usize, lw.as_ptr());
            item(m, ID_FOLDER, t(l, Key::TrayOpenFolder), false, true);
            item(m, ID_ABOUT, t(l, Key::TrayAbout), false, true);
            AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
            item(m, ID_QUIT, t(l, Key::TrayQuit), false, true);

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, 0, self.hwnd, std::ptr::null());
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            DestroyMenu(m);
            for b in bitmaps {
                windows_sys::Win32::Graphics::Gdi::DeleteObject(b as _);
            }
            if id > 0 {
                self.command(id as usize);
            }
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = APP.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else { return false };
        let Some(app) = guard.as_mut() else { return false };
        match msg {
            WM_TIMER if wp == TIMER_ID => app.tick(),
            WM_ENDSESSION if wp != 0 => app.end_for_shutdown(),
            WM_TRAY => match lp as u32 {
                WM_RBUTTONUP | WM_LBUTTONUP | WM_CONTEXTMENU => app.show_menu(),
                _ => {}
            },
            m if m == app.taskbar_created && m != 0 => app.tray.readd(),
            _ => return false,
        }
        true
    });
    if handled {
        return 0;
    }
    if msg == WM_DESTROY {
        APP.with(|cell| {
            if let Ok(mut g) = cell.try_borrow_mut() {
                g.take(); // drops the tray icon
            }
        });
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub fn run() {
    let name = wide("Local\\WhoLaggedSingleInstance");
    // Only System32 is searched for DLLs loaded by name: never the (user-writable) app folder.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let _mutex = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    // Read right away: any later call (even reading an env var) overwrites the last error.
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let paths = Paths { root: data_root() };
    let first_run = !paths.settings().exists();
    let mut settings = Settings::load(&paths.settings());
    let lang = lang_for(&settings);
    if already_running {
        // Synchronous: the process exits right after, which would kill a box on another thread.
        let (text, cap) = (wide(t(lang, Key::AlreadyRunning)), wide("Who Lagged?"));
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONINFORMATION) };
        return;
    }
    // A trace session left by a PresentMon killed in an earlier run.
    wl_collect::win::etw::stop_session(wl_collect::win::etw::SESSION_NAME);
    unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) };
    if first_run {
        settings = Settings::default();
        // As for the menu toggle: only claim "Start with Windows" if Windows took it.
        if set_autostart(settings.start_with_windows).is_err() {
            settings.start_with_windows = false;
        }
        let _ = settings.save(&paths.settings());
    }

    // Sessions cut short by a crash or kill get their report now, off the UI thread.
    // The list is taken now, before any new session can create a locked folder.
    {
        let dirs = unfinished_dirs(&paths);
        if !dirs.is_empty() {
            let paths = paths.clone();
            std::thread::spawn(move || {
                recover_dirs(&paths, &dirs, &mut EventLogCrashes, lang);
            });
        }
    }

    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("WhoLaggedWindow");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
        // A hidden top-level window (not message-only) so Explorer's TaskbarCreated broadcast reaches us.
        let title = wide("Who Lagged?");
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null());
        if hwnd.is_null() {
            return;
        }
        let tb = wide("TaskbarCreated");
        let taskbar_created = RegisterWindowMessageW(tb.as_ptr());
        // We run elevated; without this, Windows drops Explorer's TaskbarCreated broadcast to us.
        ChangeWindowMessageFilterEx(hwnd, taskbar_created, MSGFLT_ALLOW, std::ptr::null_mut());
        let (done_tx, done_rx) = channel();
        let app = App {
            hwnd,
            paths,
            settings,
            lang,
            nvml: NvmlGpu::open().map(|g| Arc::new(Mutex::new(g))),
            watcher: GameWatcher::default(),
            ticks: 0,
            active: None,
            last_report: None,
            tray: Tray::new(hwnd),
            done_tx,
            done_rx,
            taskbar_created,
            apps: Vec::new(),
        };
        APP.with(|c| *c.borrow_mut() = Some(app));
        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.refresh_tray();
            }
        });
        SetTimer(hwnd, TIMER_ID, 1000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // Let a just-ended session finish its report before exiting.
    let pending = PENDING.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default();
    for h in pending {
        let _ = h.join();
    }
}
