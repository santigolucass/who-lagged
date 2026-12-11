use wl_core::retention::{select_for_deletion, session_dir_name, StoredSession};

const GB: u64 = 1024 * 1024 * 1024;

fn sessions(n: usize, bytes: u64) -> Vec<StoredSession> {
    (0..n).map(|i| StoredSession { dir_name: format!("s{i:03}"), started_at_unix_ms: 1_000_000 + i as i64 * 1000, bytes }).collect()
}

#[test]
fn keeps_50_newest() {
    let mut all = sessions(55, 1000);
    all.reverse(); // input order must not matter
    let del = select_for_deletion(&all, 50, GB);
    assert_eq!(del, vec!["s000", "s001", "s002", "s003", "s004"]);
}

#[test]
fn bytes_limit() {
    let del = select_for_deletion(&sessions(5, 300 * 1024 * 1024), 50, GB);
    assert_eq!(del, vec!["s000", "s001"]);
}

#[test]
fn never_deletes_newest() {
    let del = select_for_deletion(&sessions(1, 2 * GB), 50, GB);
    assert!(del.is_empty());
}

#[test]
fn dir_name_sanitized() {
    // 2026-12-11 21:04 UTC
    let t = 1_797_023_040_000;
    assert_eq!(session_dir_name(t, "Phantom Blade Zero"), "2026-12-11_2104_Phantom-Blade-Zero");
    for name in ["<x>/..\\", "原神", "", "   "] {
        let d = session_dir_name(t, name);
        assert!(d.starts_with("2026-12-11_2104_"), "{d}");
        let tail = &d["2026-12-11_2104_".len()..];
        assert!(!tail.is_empty());
        assert!(tail.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "{d}");
    }
    assert_eq!(session_dir_name(t, "原神"), "2026-12-11_2104_game");
    assert!(session_dir_name(t, &"x".repeat(100)).len() <= "2026-12-11_2104_".len() + 40);
}
