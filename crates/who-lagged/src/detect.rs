//! Deciding which foreground process is a game (spec §8.2).

/// What the OS probe reports about the foreground window.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub pid: u32,
    /// File name, lowercase (e.g. "overwatch.exe").
    pub exe: String,
    pub exe_path: String,
    /// The window covers a whole monitor (exclusive or borderless fullscreen).
    pub covers_monitor: bool,
    /// The pid is in NVML's graphics process list.
    pub on_nvidia_graphics: bool,
    pub title: String,
    pub file_description: Option<String>,
}

/// Fullscreen or GPU-rendering apps that are not games.
pub const IGNORE_EXES: &[&str] = &[
    "explorer.exe", "dwm.exe", "searchhost.exe", "searchapp.exe", "startmenuexperiencehost.exe",
    "shellexperiencehost.exe", "applicationframehost.exe", "lockapp.exe", "textinputhost.exe",
    "chrome.exe", "msedge.exe", "msedgewebview2.exe", "firefox.exe", "opera.exe", "opera_gx.exe", "brave.exe",
    "vivaldi.exe", "vlc.exe", "mpc-hc64.exe", "mpc-be64.exe", "potplayermini64.exe", "wmplayer.exe",
    "video.ui.exe", "discord.exe", "obs64.exe", "obs32.exe", "steam.exe", "steamwebhelper.exe",
    "epicgameslauncher.exe", "battle.net.exe", "eadesktop.exe", "origin.exe", "galaxyclient.exe", "upc.exe",
    "ubisoftconnect.exe", "riotclientservices.exe", "riotclientux.exe", "spotify.exe", "who-lagged.exe",
    "presentmon.exe", "nvidia app.exe", "nvidia share.exe", "nvcontainer.exe", "nvidia overlay.exe",
    "taskmgr.exe", "code.exe", "teams.exe", "ms-teams.exe", "zoom.exe", "slack.exe", "photoshop.exe",
    "premiere pro.exe", "afterfx.exe", "resolve.exe", "blender.exe", "msedge_proxy.exe", "netflix.exe",
];

pub fn is_game_candidate(w: &WindowInfo, never_track: &[String]) -> bool {
    let exe = w.exe.to_ascii_lowercase();
    (w.covers_monitor || w.on_nvidia_graphics)
        && !IGNORE_EXES.contains(&exe.as_str())
        && !never_track.iter().any(|n| n.eq_ignore_ascii_case(&exe))
}

/// FileDescription → window title → exe name without ".exe".
pub fn display_name(w: &WindowInfo) -> String {
    if let Some(d) = w.file_description.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        return d.to_string();
    }
    let t = w.title.trim();
    if !t.is_empty() {
        return t.to_string();
    }
    let file = w.exe_path.rsplit(['\\', '/']).next().filter(|f| !f.is_empty()).unwrap_or(&w.exe);
    let stem = file.len().checked_sub(4).filter(|&i| file[i..].eq_ignore_ascii_case(".exe")).map_or(file, |i| &file[..i]);
    stem.to_string()
}

const HOLD_MS: u64 = 10_000;

/// Reports a game once the same candidate pid has held the foreground for 10 s.
#[derive(Debug, Default)]
pub struct GameWatcher {
    current: Option<(u32, u64)>,
    reported: bool,
}

impl GameWatcher {
    pub fn observe(&mut self, now_ms: u64, fg: Option<&WindowInfo>, never_track: &[String]) -> Option<WindowInfo> {
        let Some(w) = fg.filter(|w| is_game_candidate(w, never_track)) else {
            self.reset();
            return None;
        };
        match self.current {
            Some((pid, _)) if pid == w.pid => {}
            _ => {
                self.current = Some((w.pid, now_ms));
                self.reported = false;
            }
        }
        let (_, since) = self.current?;
        if !self.reported && now_ms.saturating_sub(since) >= HOLD_MS {
            self.reported = true;
            return Some(w.clone());
        }
        None
    }

    pub fn reset(&mut self) {
        self.current = None;
        self.reported = false;
    }
}
