use std::fs;
use std::path::PathBuf;
use who_lagged::settings::Settings;
use who_lagged::storage::{finalize_session, recover_unfinished, Paths};
use wl_collect::fake::FakeCrashes;
use wl_core::analysis::analyze;
use wl_core::format::{read_session, SessionWriter};
use wl_core::model::{CrashKind, SessionHeader};
use wl_core::synth::scenario;
use wl_core::text::Lang;
use wl_core::thresholds::Thresholds;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("wl-test-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write_session(paths: &Paths, header: &SessionHeader, recs: &[wl_core::model::Record]) -> PathBuf {
    let dir = paths.new_session_dir(header).unwrap();
    let f = fs::File::create(dir.join("session.wlg")).unwrap();
    let mut w = SessionWriter::new(f, header).unwrap();
    for r in recs {
        w.write(r).unwrap();
    }
    w.flush().unwrap();
    dir
}

#[test]
fn settings_roundtrip_and_bad_file_defaults() {
    let root = tmp("settings");
    let p = root.join("settings.toml");
    assert_eq!(Settings::load(&p), Settings::default());
    let mut s = Settings::default();
    assert!(s.open_report_on_exit && s.start_with_windows);
    s.lang = Some("pt-BR".into());
    s.never_track.push("Game.exe".into());
    s.save(&p).unwrap();
    assert_eq!(Settings::load(&p), s);
    fs::write(&p, "this is = = not toml").unwrap();
    assert_eq!(Settings::load(&p), Settings::default());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn finalize_writes_report_and_index() {
    let root = tmp("finalize");
    let paths = Paths { root: root.clone() };
    let s = scenario("gpu-thermal").unwrap();
    let dir = write_session(&paths, &s.header, &s.records);
    assert!(dir.join("recording").exists());
    let report = finalize_session(&paths, &dir, Lang::En).unwrap();
    assert!(report.ends_with("report.html") && report.exists());
    assert!(paths.index().exists());
    assert!(!dir.join("recording").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn recover_unfinished_adds_pc_crash() {
    let root = tmp("recover");
    let paths = Paths { root: root.clone() };
    let s = scenario("healthy").unwrap();
    let dir = write_session(&paths, &s.header, &s.records);
    let f = dir.join("session.wlg");
    let len = fs::metadata(&f).unwrap().len();
    fs::OpenOptions::new().write(true).open(&f).unwrap().set_len(len - 7).unwrap();
    let crash_at = s.header.started_at_unix_ms + 700_000;
    let mut crashes = FakeCrashes(vec![(crash_at, CrashKind::PcCrash)]);
    let reports = recover_unfinished(&paths, &mut crashes, Lang::En).unwrap();
    assert_eq!(reports.len(), 1);
    let back = read_session(fs::File::open(&f).unwrap()).unwrap();
    let a = analyze(&back, &Thresholds::default());
    assert_eq!(a.verdict.crash.map(|c| c.kind), Some(CrashKind::PcCrash));
    assert!(!dir.join("recording").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn recover_without_crash_event_just_finalizes() {
    let root = tmp("recover2");
    let paths = Paths { root: root.clone() };
    let s = scenario("healthy").unwrap();
    let dir = write_session(&paths, &s.header, &s.records);
    let reports = recover_unfinished(&paths, &mut FakeCrashes(vec![]), Lang::En).unwrap();
    assert_eq!(reports.len(), 1);
    assert!(dir.join("report.html").exists());
    let back = read_session(fs::File::open(dir.join("session.wlg")).unwrap()).unwrap();
    assert_eq!(analyze(&back, &Thresholds::default()).verdict.crash, None);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn retention_keeps_50() {
    let root = tmp("retention");
    let paths = Paths { root: root.clone() };
    let base = scenario("healthy").unwrap().header;
    let mut last = PathBuf::new();
    for i in 0..52 {
        let mut h = base.clone();
        h.started_at_unix_ms += i * 3_600_000;
        last = write_session(&paths, &h, &[]);
        fs::remove_file(last.join("recording")).unwrap();
    }
    fs::write(last.join("recording"), b"").unwrap();
    finalize_session(&paths, &last, Lang::En).unwrap();
    assert_eq!(fs::read_dir(paths.sessions()).unwrap().count(), 50);
    assert!(last.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn dir_name_collision_gets_suffix() {
    let root = tmp("collide");
    let paths = Paths { root: root.clone() };
    let h = scenario("healthy").unwrap().header;
    let a = paths.new_session_dir(&h).unwrap();
    let b = paths.new_session_dir(&h).unwrap();
    assert_ne!(a, b);
    assert!(b.file_name().unwrap().to_string_lossy().ends_with("-2"));
    fs::remove_dir_all(root).unwrap();
}

/// A recording that fails to start (disk full, file locked) leaves nothing behind: no empty
/// folder for the history page, nothing for start-up recovery to trip on.
#[test]
fn abandoned_session_dir_is_removed() {
    let paths = Paths { root: tmp("abandon") };
    let dir = paths.new_session_dir(&wl_core::synth::default_header("Test Game")).unwrap();
    who_lagged::storage::abandon_session_dir(&dir);
    assert!(!dir.exists());
    assert!(who_lagged::storage::unfinished_dirs(&paths).is_empty());
}
