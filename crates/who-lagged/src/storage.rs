//! Session folders, report generation, history index, retention and crash recovery.
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use wl_collect::CrashSource;
use wl_core::analysis::analyze;
use wl_core::analysis::rules::Culprit;
use wl_core::analysis::verdict::Confidence;
use wl_core::format::{read_session, Session, SessionWriter};
use wl_core::model::{record_time, CrashKind, Marker, MarkerKind, Record, SessionHeader};
use wl_core::retention::{select_for_deletion, session_dir_name, StoredSession};
use wl_core::text::Lang;
use wl_core::thresholds::Thresholds;
use wl_report::html::{render_html, render_index, IndexEntry};

pub const SESSION_FILE: &str = "session.wlg";
pub const REPORT_FILE: &str = "report.html";
pub const LOCK_FILE: &str = "recording";
const SUMMARY_FILE: &str = "summary.json";
const MAX_SESSIONS: usize = 50;
const MAX_BYTES: u64 = 1 << 30;

/// Finalize, retention and the index touch shared files; only one thread does that at a time.
static STORE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `%LOCALAPPDATA%\WhoLagged` (or a test folder).
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn sessions(&self) -> PathBuf {
        self.root.join("sessions")
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.toml")
    }
    pub fn index(&self) -> PathBuf {
        self.root.join("index.html")
    }

    /// Creates `sessions/<local date>_<game>[-N]/` with a `recording` lock file inside.
    pub fn new_session_dir(&self, header: &SessionHeader) -> io::Result<PathBuf> {
        fs::create_dir_all(self.sessions())?;
        let base = session_dir_name(header.local_start_ms(), &header.game.display_name);
        let mut n = 1;
        loop {
            let name = if n == 1 { base.clone() } else { format!("{base}-{n}") };
            let dir = self.sessions().join(name);
            match fs::create_dir(&dir) {
                Ok(()) => {
                    fs::write(dir.join(LOCK_FILE), b"")?;
                    return Ok(dir);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e),
            }
        }
    }
}

/// Removes a session folder whose recording could not start.
pub fn abandon_session_dir(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

/// What the history page needs, cached per session so the index never re-analyzes.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SummaryCache {
    game: String,
    started_at_unix_ms: i64,
    duration_s: f64,
    avg_fps: f32,
    top: Option<Culprit>,
    confidence: Option<Confidence>,
    crash: Option<CrashKind>,
    insufficient: bool,
}

fn read_dir_session(dir: &Path) -> io::Result<Session> {
    let f = fs::File::open(dir.join(SESSION_FILE))?;
    read_session(io::BufReader::new(f)).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))
}

/// Analyzes the session, writes report.html, refreshes the index and applies retention.
pub fn finalize_session(paths: &Paths, dir: &Path, lang: Lang) -> io::Result<PathBuf> {
    let _guard = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = read_dir_session(dir)?;
    let a = analyze(&s, &Thresholds::default());
    let report = dir.join(REPORT_FILE);
    fs::write(&report, render_html(&s, &a, lang))?;
    let cache = SummaryCache {
        game: s.header.game.display_name.clone(),
        started_at_unix_ms: s.header.local_start_ms(),
        duration_s: a.summary.duration_s,
        avg_fps: a.summary.avg_fps,
        top: a.verdict.top,
        confidence: a.verdict.confidence,
        crash: a.verdict.crash.as_ref().map(|c| c.kind),
        insufficient: a.summary.insufficient,
    };
    fs::write(dir.join(SUMMARY_FILE), serde_json::to_vec(&cache).map_err(io::Error::other)?)?;
    let _ = fs::remove_file(dir.join(LOCK_FILE));
    // Best effort: a folder held open by antivirus or Explorer must not hide the new report.
    apply_retention(paths, dir);
    let _ = rebuild_index(paths, lang);
    Ok(report)
}

fn dir_bytes(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|it| it.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum())
        .unwrap_or(0)
}

fn session_dirs(paths: &Paths) -> Vec<PathBuf> {
    fs::read_dir(paths.sessions())
        .map(|it| it.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}

fn apply_retention(paths: &Paths, keep: &Path) {
    let all: Vec<StoredSession> = session_dirs(paths)
        .iter()
        .map(|d| StoredSession {
            dir_name: d.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            // Folder names start with the local date, so they sort by age; the one just
            // finalized is forced newest.
            started_at_unix_ms: if d == keep { i64::MAX } else { 0 },
            bytes: dir_bytes(d),
        })
        .collect();
    let mut sorted = all.clone();
    sorted.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
    let ordered: Vec<StoredSession> = sorted
        .into_iter()
        .enumerate()
        .map(|(i, mut s)| {
            if s.started_at_unix_ms != i64::MAX {
                s.started_at_unix_ms = i as i64;
            }
            s
        })
        .collect();
    for name in select_for_deletion(&ordered, MAX_SESSIONS, MAX_BYTES) {
        let d = paths.sessions().join(&name);
        if !d.join(LOCK_FILE).exists() {
            let _ = fs::remove_dir_all(d);
        }
    }
}

/// Rewrites index.html from each session's cached summary.
pub fn rebuild_index(paths: &Paths, lang: Lang) -> io::Result<()> {
    let mut entries = Vec::new();
    for d in session_dirs(paths) {
        let Ok(bytes) = fs::read(d.join(SUMMARY_FILE)) else { continue };
        let Ok(c) = serde_json::from_slice::<SummaryCache>(&bytes) else { continue };
        entries.push(IndexEntry {
            dir_name: d.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            game: c.game,
            started_at_unix_ms: c.started_at_unix_ms,
            duration_s: c.duration_s,
            avg_fps: c.avg_fps,
            top: c.top,
            confidence: c.confidence,
            crash: c.crash,
            insufficient: c.insufficient,
        });
    }
    fs::create_dir_all(&paths.root)?;
    fs::write(paths.index(), render_index(&entries, lang))
}

/// Session folders still holding a `recording` lock (the app was killed or the PC crashed).
/// Call before any new session starts, so a live session is never mistaken for a dead one.
pub fn unfinished_dirs(paths: &Paths) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = session_dirs(paths).into_iter().filter(|d| d.join(LOCK_FILE).exists()).collect();
    v.sort();
    v
}

/// Gives each folder in `dirs` a report. A Kernel-Power 41 / BugCheck after the last record adds a
/// "PC crashed" marker. A folder that fails is skipped; the others still recover.
pub fn recover_dirs(paths: &Paths, dirs: &[PathBuf], crashes: &mut dyn CrashSource, lang: Lang) -> Vec<PathBuf> {
    dirs.iter().filter_map(|d| recover_one(paths, d, crashes, lang).ok()).collect()
}

fn recover_one(paths: &Paths, dir: &Path, crashes: &mut dyn CrashSource, lang: Lang) -> io::Result<PathBuf> {
    let s = match read_dir_session(dir) {
        Ok(s) => s,
        Err(e) => {
            let _ = fs::remove_file(dir.join(LOCK_FILE));
            return Err(e);
        }
    };
    let last_t = s.records.iter().map(record_time).filter(|t| t.is_finite()).fold(0.0, f64::max);
    let last_unix = s.header.started_at_unix_ms + last_t as i64;
    let pc_crash = crashes
        .crashes_between(&s.header.game.exe, last_unix, last_unix + PC_CRASH_WINDOW_MS)
        .iter()
        .any(|(_, k)| *k == CrashKind::PcCrash);
    if pc_crash {
        let tmp = dir.join("session.wlg.tmp");
        let mut w = SessionWriter::new(io::BufWriter::new(fs::File::create(&tmp)?), &s.header)?;
        for r in &s.records {
            w.write(r)?;
        }
        w.write(&Record::Marker(Marker { t_ms: last_t, kind: MarkerKind::Crash(CrashKind::PcCrash) }))?;
        w.into_inner()?;
        fs::rename(&tmp, dir.join(SESSION_FILE))?;
    }
    finalize_session(paths, dir, lang)
}

/// A crash logged within a day of the session's last record is taken as the session's crash.
const PC_CRASH_WINDOW_MS: i64 = 24 * 3_600_000;

/// All unfinished sessions; see `recover_dirs`.
pub fn recover_unfinished(paths: &Paths, crashes: &mut dyn CrashSource, lang: Lang) -> io::Result<Vec<PathBuf>> {
    Ok(recover_dirs(paths, &unfinished_dirs(paths), crashes, lang))
}
