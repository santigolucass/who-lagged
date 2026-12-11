use std::fs;
use std::path::PathBuf;
use who_lagged::autostart::{schtasks_create_args, task_xml};
use who_lagged::storage::{finalize_session, recover_dirs, unfinished_dirs, Paths};
use wl_collect::fake::FakeCrashes;
use wl_core::format::SessionWriter;
use wl_core::synth::scenario;
use wl_core::text::Lang;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("wl-rf-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn session(paths: &Paths, shift_h: i64) -> PathBuf {
    let mut s = scenario("healthy").unwrap();
    s.header.started_at_unix_ms += shift_h * 3_600_000;
    let dir = paths.new_session_dir(&s.header).unwrap();
    let mut w = SessionWriter::new(fs::File::create(dir.join("session.wlg")).unwrap(), &s.header).unwrap();
    for r in &s.records {
        w.write(r).unwrap();
    }
    w.flush().unwrap();
    dir
}

#[test]
fn one_bad_folder_does_not_stop_recovery() {
    let root = tmp("badfolder");
    let paths = Paths { root: root.clone() };
    let bad = session(&paths, 0);
    fs::create_dir(bad.join("report.html")).unwrap(); // writing the report fails
    let good = session(&paths, 1);
    let dirs = unfinished_dirs(&paths);
    assert_eq!(dirs.len(), 2);
    let reports = recover_dirs(&paths, &dirs, &mut FakeCrashes(vec![]), Lang::En);
    assert_eq!(reports.len(), 1);
    assert!(good.join("report.html").is_file());
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn retention_failure_still_returns_report() {
    use std::os::unix::fs::PermissionsExt;
    let root = tmp("retfail");
    let paths = Paths { root: root.clone() };
    let mut dirs = Vec::new();
    for i in 0..51 {
        let d = session(&paths, i);
        fs::remove_file(d.join("recording")).unwrap();
        dirs.push(d);
    }
    // The oldest folder can't be deleted (a locked subfolder).
    let locked = dirs[0].join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("f"), b"x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    let last = dirs.last().unwrap();
    fs::write(last.join("recording"), b"").unwrap();
    let r = finalize_session(&paths, last, Lang::En);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(r.is_ok(), "{r:?}");
    assert!(paths.index().exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn autostart_task_survives_battery_and_long_uptime() {
    let x = task_xml(std::path::Path::new("C:\\Program Files\\WhoLagged\\who-lagged.exe"), "PC\\lucas");
    assert!(x.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    assert!(x.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
    assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    assert!(x.contains("<RunLevel>HighestAvailable</RunLevel>"));
    assert!(x.contains("<UserId>PC\\lucas</UserId>"));
    assert!(x.contains("<Command>C:\\Program Files\\WhoLagged\\who-lagged.exe</Command>"));
    let a = schtasks_create_args(std::path::Path::new("C:\\t\\task.xml"));
    assert_eq!(a, ["/Create", "/TN", "Who Lagged", "/XML", "C:\\t\\task.xml", "/F"]);
}

#[test]
fn task_xml_escapes_ampersand() {
    let x = task_xml(std::path::Path::new("C:\\R&D\\who-lagged.exe"), "PC\\a&b");
    assert!(x.contains("C:\\R&amp;D\\who-lagged.exe") && x.contains("PC\\a&amp;b"));
}
