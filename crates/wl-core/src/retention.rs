//! Which old sessions to delete, and how session folders are named.

#[derive(Debug, Clone, PartialEq)]
pub struct StoredSession {
    pub dir_name: String,
    pub started_at_unix_ms: i64,
    pub bytes: u64,
}

/// Oldest-first deletions until at most `max_count` sessions and `max_bytes` remain.
/// The newest session is never deleted.
pub fn select_for_deletion(all: &[StoredSession], max_count: usize, max_bytes: u64) -> Vec<String> {
    let mut v: Vec<&StoredSession> = all.iter().collect();
    v.sort_by_key(|s| s.started_at_unix_ms);
    let mut count = v.len();
    let mut bytes: u64 = v.iter().map(|s| s.bytes).sum();
    let mut out = Vec::new();
    for s in v.iter().take(v.len().saturating_sub(1)) {
        if count <= max_count && bytes <= max_bytes {
            break;
        }
        out.push(s.dir_name.clone());
        count -= 1;
        bytes = bytes.saturating_sub(s.bytes);
    }
    out
}

/// "2026-12-11_2104_Phantom-Blade-Zero" (UTC). Safe on every file system.
pub fn session_dir_name(started_at_unix_ms: i64, game_display_name: &str) -> String {
    let mut name = String::new();
    let mut dash = false;
    for c in game_display_name.chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c);
            dash = false;
        } else if !dash && !name.is_empty() {
            name.push('-');
            dash = true;
        }
    }
    let mut name: String = name.trim_end_matches('-').chars().take(40).collect();
    name = name.trim_end_matches('-').to_string();
    if name.is_empty() {
        name = "game".into();
    }
    let (y, mo, d, h, mi) = civil(started_at_unix_ms);
    format!("{y:04}-{mo:02}-{d:02}_{h:02}{mi:02}_{name}")
}

/// UTC (year, month, day, hour, minute) from unix ms.
pub fn civil(unix_ms: i64) -> (i64, i64, i64, i64, i64) {
    let secs = unix_ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, rem / 3600, (rem % 3600) / 60)
}
