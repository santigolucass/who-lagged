//! What is in the foreground, and is the game still running. Never reads game memory.
use super::{from_wide, wide};
use crate::detect::WindowInfo;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{RECT, WAIT_OBJECT_0};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, QueryFullProcessImageNameW, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetShellWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId};
use wl_collect::win::nvml::NvmlGpu;
use wl_collect::win::util::ProcHandle;

pub fn exe_path(h: &ProcHandle) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = buf.len() as u32;
    (unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut size) } != 0).then(|| from_wide(&buf[..size as usize]))
}

pub fn foreground_window_info(nvml: Option<&Arc<Mutex<NvmlGpu>>>) -> Option<WindowInfo> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() || hwnd == unsafe { GetShellWindow() } {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let path = exe_path(&ProcHandle::open(pid)?)?;
    let exe = path.rsplit('\\').next().unwrap_or(&path).to_ascii_lowercase();

    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let covers_monitor = unsafe { GetWindowRect(hwnd, &mut r) } != 0
        && unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) } != 0
        && r.left <= mi.rcMonitor.left
        && r.top <= mi.rcMonitor.top
        && r.right >= mi.rcMonitor.right
        && r.bottom >= mi.rcMonitor.bottom;
    // Ask NVML only for windowed apps; fullscreen already qualifies.
    let (on_nvidia_graphics, gpu_pct) = if covers_monitor {
        (false, None)
    } else {
        nvml.and_then(|g| g.lock().ok().map(|mut g| {
            let on = g.graphics_pids().contains(&pid);
            // Use since the previous probe (~3 s). Empty means the driver doesn't report it.
            let pct = g.process_gpu_pct_checked().map(|u| u.iter().find(|(p, _)| *p == pid).map_or(0.0, |u| u.1));
            (on, pct)
        }))
        .unwrap_or((false, None))
    };

    let mut title = [0u16; 256];
    let n = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
    Some(WindowInfo {
        pid,
        exe,
        exe_path: path,
        covers_monitor,
        on_nvidia_graphics,
        gpu_pct,
        title: from_wide(&title[..n]),
        file_description: None,
    })
}

/// The exe's FileDescription version string (e.g. "Overwatch"), read once at detection.
pub fn file_description(path: &str) -> Option<String> {
    let p = wide(path);
    let size = unsafe { GetFileVersionInfoSizeW(p.as_ptr(), std::ptr::null_mut()) };
    if size == 0 || size > 4 << 20 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    if unsafe { GetFileVersionInfoW(p.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let mut ptr = std::ptr::null_mut();
    let mut len = 0u32;
    let q = wide("\\VarFileInfo\\Translation");
    let (lang, cp) = if unsafe { VerQueryValueW(data.as_ptr().cast(), q.as_ptr(), &mut ptr, &mut len) } != 0 && len >= 4 {
        let t = unsafe { std::slice::from_raw_parts(ptr as *const u16, 2) };
        (t[0], t[1])
    } else {
        (0x0409, 0x04b0)
    };
    let q = wide(&format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\FileDescription"));
    if unsafe { VerQueryValueW(data.as_ptr().cast(), q.as_ptr(), &mut ptr, &mut len) } == 0 || len == 0 {
        return None;
    }
    let s = unsafe { std::slice::from_raw_parts(ptr as *const u16, len as usize) };
    Some(from_wide(s)).filter(|s| !s.trim().is_empty())
}

/// None while running; Some(exit code) once the process has ended.
pub fn exited(h: &ProcHandle) -> Option<Option<i32>> {
    if unsafe { WaitForSingleObject(h.0, 0) } != WAIT_OBJECT_0 {
        return None;
    }
    let mut code = 0u32;
    Some((unsafe { GetExitCodeProcess(h.0, &mut code) } != 0).then_some(code as i32))
}
