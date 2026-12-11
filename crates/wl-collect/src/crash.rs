//! Which Windows event-log entries mean a crash.
use wl_core::model::CrashKind;

#[derive(Debug, Clone, PartialEq)]
pub struct EventRecord {
    /// "Application" or "System".
    pub channel: String,
    pub provider: String,
    pub event_id: u32,
    /// 1 critical, 2 error, 3 warning, 4 information.
    pub level: u8,
    pub unix_ms: i64,
    /// `<EventData><Data>` values in order.
    pub data: Vec<String>,
}

const WER_CRASH_EVENTS: &[&str] = &["APPCRASH", "BEX", "BEX64", "AppHangB1"];

fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    u32::from_str_radix(s, 16).ok()
}

pub fn classify_event(e: &EventRecord, game_exe: &str) -> Option<CrashKind> {
    let is_game = |s: &String| s.trim().eq_ignore_ascii_case(game_exe);
    match (e.channel.as_str(), e.provider.as_str(), e.event_id) {
        ("Application", "Application Error", 1000) if e.data.first().is_some_and(is_game) => {
            Some(CrashKind::GameCrash { exception_code: e.data.get(6).and_then(|s| parse_hex(s)) })
        }
        ("Application", "Windows Error Reporting", 1001)
            if e.data.iter().any(is_game) && e.data.get(2).is_some_and(|n| WER_CRASH_EVENTS.contains(&n.as_str())) =>
        {
            Some(CrashKind::GameCrash { exception_code: None })
        }
        ("System", "Display", 4101) | ("System", "nvlddmkm", 13 | 153) => Some(CrashKind::DriverReset),
        // Only fatal/uncorrected WHEA errors; corrected-error warnings are routine on many PCs.
        ("System", "Microsoft-Windows-WHEA-Logger", _) if matches!(e.level, 1 | 2) => Some(CrashKind::HardwareError),
        ("System", "Microsoft-Windows-Kernel-Power", 41) | ("System", "Microsoft-Windows-WER-SystemErrorReporting", 1001) => {
            Some(CrashKind::PcCrash)
        }
        _ => None,
    }
}

fn same_kind(a: &CrashKind, b: &CrashKind) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// Sorts by time and collapses repeats of the same kind within 10 s (keeps the first).
pub fn dedupe_crashes(mut v: Vec<(i64, CrashKind)>) -> Vec<(i64, CrashKind)> {
    v.sort_by_key(|(t, _)| *t);
    let mut out: Vec<(i64, CrashKind)> = Vec::new();
    for (t, k) in v {
        if !out.iter().any(|(t0, k0)| same_kind(k0, &k) && t - t0 <= 10_000) {
            out.push((t, k));
        }
    }
    out
}

/// XPath queries for crash-related events created at or after `from_iso` (UTC). PC crashes get their
/// own query so a flood of other System events can't crowd them out.
pub fn crash_queries(from_iso: &str) -> [(&'static str, String); 3] {
    let time = format!("TimeCreated[@SystemTime>='{from_iso}']");
    [
        (
            "Application",
            format!(
                "*[System[((Provider[@Name='Application Error'] and EventID=1000) or \
                 (Provider[@Name='Windows Error Reporting'] and EventID=1001)) and {time}]]"
            ),
        ),
        (
            "System",
            format!(
                "*[System[((Provider[@Name='Display'] and EventID=4101) or \
                 (Provider[@Name='nvlddmkm'] and (EventID=13 or EventID=153)) or \
                 (Provider[@Name='Microsoft-Windows-WHEA-Logger'] and (Level=1 or Level=2))) and {time}]]"
            ),
        ),
        (
            "System",
            format!(
                "*[System[((Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=41) or \
                 (Provider[@Name='Microsoft-Windows-WER-SystemErrorReporting'] and EventID=1001)) and {time}]]"
            ),
        ),
    ]
}

/// "2026-12-11T18:00:00.000Z" from unix ms.
pub fn iso_utc(unix_ms: i64) -> String {
    let (y, mo, d, h, mi) = wl_core::retention::civil(unix_ms);
    let s = unix_ms.div_euclid(1000).rem_euclid(60);
    let ms = unix_ms.rem_euclid(1000);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{ms:03}Z")
}

/// Pulls provider, event id, UTC time and Data values out of one event's XML.
pub fn parse_event_xml(channel: &str, xml: &str) -> Option<EventRecord> {
    let attr = |tag: &str, name: &str| -> Option<String> {
        let start = xml.find(&format!("<{tag} "))?;
        let rest = &xml[start..];
        let end = rest.find('>')?;
        let head = &rest[..end];
        let k = head.find(&format!("{name}='")).map(|i| (i, '\'')).or_else(|| head.find(&format!("{name}=\"")).map(|i| (i, '"')))?;
        let v = &head[k.0 + name.len() + 2..];
        Some(v[..v.find(k.1)?].to_string())
    };
    let provider = attr("Provider", "Name")?;
    let id_start = xml.find("<EventID")?;
    let id_rest = &xml[id_start..];
    let gt = id_rest.find('>')?;
    let id_end = id_rest.find("</EventID>")?;
    let event_id: u32 = id_rest[gt + 1..id_end].trim().parse().ok()?;
    let level: u8 = xml
        .find("<Level>")
        .and_then(|i| {
            let rest = &xml[i + 7..];
            rest[..rest.find('<')?].trim().parse().ok()
        })
        .unwrap_or(4);
    let time = attr("TimeCreated", "SystemTime")?;
    let unix_ms = parse_iso_utc(&time)?;
    let mut data = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<Data") {
        rest = &rest[i + 5..];
        if rest.starts_with('/') || rest.starts_with(" />") || rest.starts_with("/>") {
            data.push(String::new());
            continue;
        }
        let Some(gt) = rest.find('>') else { break };
        if rest[..gt].ends_with('/') {
            data.push(String::new());
            rest = &rest[gt + 1..];
            continue;
        }
        let Some(end) = rest.find("</Data>") else { break };
        data.push(unescape(&rest[gt + 1..end]));
        rest = &rest[end + 7..];
    }
    Some(EventRecord { channel: channel.to_string(), provider, event_id, level, unix_ms, data })
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// "2026-12-11T18:00:00.1234567Z" → unix ms.
pub fn parse_iso_utc(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let n = |a: usize, l: usize| s.get(a..a + l)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 2)?, n(8, 2)?, n(11, 2)?, n(14, 2)?, n(17, 2)?);
    let frac: i64 = if b.get(19) == Some(&b'.') {
        let digits: String = s[20..].chars().take_while(|c| c.is_ascii_digit()).take(3).collect();
        format!("{digits:0<3}").parse().ok()?
    } else {
        0
    };
    // days from civil (Howard Hinnant)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 24 + h) * 60 + mi) * 60_000 + se * 1000 + frac)
}
