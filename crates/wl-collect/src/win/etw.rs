//! Stopping a leftover ETW trace session by name.
use super::util::wide;
use windows_sys::Win32::System::Diagnostics::Etw::{
    ControlTraceW, CONTROLTRACE_HANDLE, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_PROPERTIES,
};

/// PresentMon's session name (`--session_name`).
pub const SESSION_NAME: &str = "WhoLagged";

/// Stops the real-time trace session `name` if it is still running. A killed PresentMon leaves its
/// session (and the system-wide present providers) running; this ends it. No-op if it isn't running.
pub fn stop_session(name: &str) {
    // The properties block is followed by room for the logger and log-file names (ETW writes them).
    const EXTRA: usize = 2 * 1024 * 2;
    let size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + EXTRA;
    let mut buf = vec![0u64; size.div_ceil(8)];
    let props = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    let name_w = wide(name);
    unsafe {
        (*props).Wnode.BufferSize = size as u32;
        (*props).LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        (*props).LogFileNameOffset = (std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + EXTRA / 2) as u32;
        ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, name_w.as_ptr(), props, EVENT_TRACE_CONTROL_STOP);
    }
}
