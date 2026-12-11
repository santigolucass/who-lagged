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

/// Every top-level window with its process, for the "Record an open app" menu.
pub fn top_windows() -> Vec<crate::detect::TopWindow> {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowLongPtrW, IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
    };

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lp as *mut Vec<HWND>) };
        out.push(hwnd);
        1
    }
    let mut hwnds: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut hwnds as *mut Vec<HWND> as LPARAM) };

    let mut paths: Vec<(u32, Option<String>)> = Vec::new();
    let mut out = Vec::new();
    for hwnd in hwnds {
        let visible = unsafe { IsWindowVisible(hwnd) } != 0;
        if !visible {
            continue;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == 0 {
            continue;
        }
        let mut title = [0u16; 256];
        let n = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        let owned = !unsafe { GetWindow(hwnd, GW_OWNER) }.is_null();
        let mut cloaked = 0u32;
        unsafe {
            DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4);
        }
        // One image-path lookup per process.
        let path = match paths.iter().find(|p| p.0 == pid) {
            Some(p) => p.1.clone(),
            None => {
                let p = ProcHandle::open(pid).and_then(|h| exe_path(&h));
                paths.push((pid, p.clone()));
                p
            }
        };
        let Some(path) = path else { continue };
        let exe = path.rsplit('\\').next().unwrap_or(&path).to_ascii_lowercase();
        out.push(crate::detect::TopWindow {
            pid,
            exe,
            exe_path: path,
            title: from_wide(&title[..n]),
            visible,
            tool_window: ex & WS_EX_TOOLWINDOW != 0,
            owned,
            cloaked: cloaked != 0,
        });
    }
    out
}

/// The exe's small icon as a 32-bit bitmap for a menu item (caller deletes it). None if it has none.
pub fn small_icon_bitmap(exe_path: &str) -> Option<windows_sys::Win32::Graphics::Gdi::HBITMAP> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::Shell::ExtractIconExW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, GetSystemMetrics, DI_NORMAL, HICON, SM_CXSMICON, SM_CYSMICON};
    let path = wide(exe_path);
    let mut icon: HICON = std::ptr::null_mut();
    let n = unsafe { ExtractIconExW(path.as_ptr(), 0, std::ptr::null_mut(), &mut icon, 1) };
    if n == 0 || icon.is_null() {
        return None;
    }
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)) };
    let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h; // top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateDIBSection(screen, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        ReleaseDC(std::ptr::null_mut(), screen);
        if bmp.is_null() {
            DeleteDC(dc);
            DestroyIcon(icon);
            return None;
        }
        let old = SelectObject(dc, bmp as HGDIOBJ);
        DrawIconEx(dc, 0, 0, icon, w, h, 0, std::ptr::null_mut(), DI_NORMAL);
        SelectObject(dc, old);
        DeleteDC(dc);
        DestroyIcon(icon);
        Some(bmp)
    }
}
