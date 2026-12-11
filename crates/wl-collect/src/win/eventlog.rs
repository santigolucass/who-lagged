//! Crash events from the Windows event log (Application + System channels).
use super::util::{from_wide, wide};
use crate::crash::{classify_event, crash_queries, dedupe_crashes, iso_utc, parse_event_xml};
use crate::CrashSource;
use windows_sys::Win32::System::EventLog::*;
use wl_core::model::CrashKind;

#[derive(Default)]
pub struct EventLogCrashes;

fn query(channel: &str, xpath: &str, out: &mut Vec<crate::crash::EventRecord>) {
    let (c, q) = (wide(channel), wide(xpath));
    let rs = unsafe { EvtQuery(0, c.as_ptr(), q.as_ptr(), EvtQueryChannelPath | EvtQueryForwardDirection) };
    if rs == 0 {
        return;
    }
    let mut buf: Vec<u16> = vec![0; 8192];
    let mut handles = [0isize; 16];
    // Bounded: crash events are rare; never read more than a few hundred.
    for _ in 0..32 {
        let mut n = 0u32;
        if unsafe { EvtNext(rs, handles.len() as u32, handles.as_mut_ptr(), 1000, 0, &mut n) } == 0 || n == 0 {
            break;
        }
        for &h in &handles[..n as usize] {
            let (mut used, mut props) = (0u32, 0u32);
            let mut ok = unsafe {
                EvtRender(0, h, EvtRenderEventXml, (buf.len() * 2) as u32, buf.as_mut_ptr().cast(), &mut used, &mut props)
            } != 0;
            if !ok && used as usize > buf.len() * 2 && used < 1 << 20 {
                buf.resize(used as usize / 2 + 1, 0);
                ok = unsafe {
                    EvtRender(0, h, EvtRenderEventXml, (buf.len() * 2) as u32, buf.as_mut_ptr().cast(), &mut used, &mut props)
                } != 0;
            }
            if ok {
                if let Some(e) = parse_event_xml(channel, &from_wide(&buf)) {
                    out.push(e);
                }
            }
            unsafe { EvtClose(h) };
        }
    }
    unsafe { EvtClose(rs) };
}

impl CrashSource for EventLogCrashes {
    fn crashes_between(&mut self, game_exe: &str, from_unix_ms: i64, to_unix_ms: i64) -> Vec<(i64, CrashKind)> {
        let mut events = Vec::new();
        for (channel, xpath) in crash_queries(&iso_utc(from_unix_ms)) {
            query(channel, &xpath, &mut events);
        }
        let found = events
            .iter()
            .filter(|e| e.unix_ms >= from_unix_ms && e.unix_ms <= to_unix_ms)
            .filter_map(|e| classify_event(e, game_exe).map(|k| (e.unix_ms, k)))
            .collect();
        dedupe_crashes(found)
    }
}
