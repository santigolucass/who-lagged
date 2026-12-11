use who_lagged::detect::{display_name, is_game_candidate, GameWatcher, WindowInfo};

fn win(pid: u32, exe: &str, full: bool) -> WindowInfo {
    WindowInfo {
        pid,
        exe: exe.to_ascii_lowercase(),
        exe_path: format!("C:\\Games\\{exe}"),
        covers_monitor: full,
        on_nvidia_graphics: false,
        gpu_pct: None,
        title: "Window".into(),
        file_description: None,
    }
}

#[test]
fn fullscreen_game_detected_after_10s() {
    let mut w = GameWatcher::default();
    let g = win(10, "Overwatch.exe", true);
    for t in [0, 3000, 6000, 9000] {
        assert!(w.observe(t, Some(&g), &[]).is_none(), "{t}");
    }
    assert_eq!(w.observe(10_000, Some(&g), &[]).map(|x| x.pid), Some(10));
}

#[test]
fn browser_fullscreen_ignored() {
    let mut w = GameWatcher::default();
    let c = win(5, "chrome.exe", true);
    for t in (0..60_000).step_by(3000) {
        assert!(w.observe(t, Some(&c), &[]).is_none());
    }
}

#[test]
fn never_track_respected() {
    let g = win(10, "overwatch.exe", true);
    assert!(!is_game_candidate(&g, &["Overwatch.exe".to_string()]));
    assert!(is_game_candidate(&g, &[]));
}

#[test]
fn switching_pid_restarts_timer() {
    let mut w = GameWatcher::default();
    let a = win(1, "a.exe", true);
    let b = win(2, "b.exe", true);
    for t in [0, 3000, 6000] {
        assert!(w.observe(t, Some(&a), &[]).is_none());
    }
    for t in [6000, 9000, 12_000, 15_000] {
        assert!(w.observe(t, Some(&b), &[]).is_none(), "{t}");
    }
    assert_eq!(w.observe(16_000, Some(&b), &[]).map(|x| x.pid), Some(2));
}

#[test]
fn windowed_non_gpu_app_ignored() {
    assert!(!is_game_candidate(&win(3, "notepad.exe", false), &[]));
    let mut g = win(4, "game.exe", false);
    g.on_nvidia_graphics = true;
    assert!(is_game_candidate(&g, &[]));
}

#[test]
fn display_name_fallbacks() {
    let mut w = win(1, "PhantomBladeZero.exe", true);
    w.file_description = Some("  Phantom Blade Zero ".into());
    assert_eq!(display_name(&w), "Phantom Blade Zero");
    w.file_description = Some("   ".into());
    w.title = "PBZ".into();
    assert_eq!(display_name(&w), "PBZ");
    w.title = " ".into();
    assert_eq!(display_name(&w), "PhantomBladeZero");
}


/// Lucas's PC: Windows 11 Notepad (not fullscreen) draws through the GPU, so it shows up in NVML's
/// graphics process list. It must not be taken for a game.
#[test]
fn windowed_app_on_gpu_but_idle_is_not_a_game() {
    let mut n = win(20, "SomeEditor.exe", false);
    n.on_nvidia_graphics = true;
    n.gpu_pct = Some(0.0);
    assert!(!is_game_candidate(&n, &[]));
    n.gpu_pct = Some(25.0);
    assert!(is_game_candidate(&n, &[]));
}

#[test]
fn notepad_never_a_game() {
    for exe in ["notepad.exe", "windowsterminal.exe", "winword.exe", "excel.exe"] {
        assert!(!is_game_candidate(&win(21, exe, true), &[]), "{exe}");
    }
}

#[test]
fn application_suffix_trimmed() {
    let mut w = win(30, "Overwatch.exe", true);
    w.file_description = Some("Overwatch Application".into());
    assert_eq!(display_name(&w), "Overwatch");
    w.file_description = Some("Application".into());
    assert_eq!(display_name(&w), "Application");
}
