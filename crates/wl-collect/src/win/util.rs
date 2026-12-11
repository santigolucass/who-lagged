//! Small Win32 helpers.
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// A process handle opened with the least rights we need; closed on drop.
pub struct ProcHandle(pub HANDLE);

impl ProcHandle {
    pub fn open(pid: u32) -> Option<ProcHandle> {
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid) };
        (!h.is_null()).then_some(ProcHandle(h))
    }

    /// Kernel + user CPU time in 100 ns units.
    pub fn cpu_100ns(&self) -> u64 {
        let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut c, mut e, mut k, mut u) = (z, z, z, z);
        if unsafe { GetProcessTimes(self.0, &mut c, &mut e, &mut k, &mut u) } == 0 {
            return 0;
        }
        ft(k) + ft(u)
    }

    pub fn working_set_bytes(&self) -> u64 {
        let mut pmc: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if unsafe { GetProcessMemoryInfo(self.0, &mut pmc, pmc.cb) } == 0 {
            return 0;
        }
        pmc.WorkingSetSize as u64
    }
}

impl Drop for ProcHandle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// Logical processors across all groups.
pub fn logical_cores() -> u32 {
    use windows_sys::Win32::System::Threading::GetActiveProcessorCount;
    unsafe { GetActiveProcessorCount(0xffff) }.max(1)
}

/// Full path of a file in System32, so an elevated process never loads a look-alike placed in
/// its own (user-writable) folder.
pub fn sys32(file: &str) -> std::path::PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32)
    } as usize;
    let dir = if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { "C:\\Windows\\System32".into() };
    std::path::Path::new(&dir).join(file)
}

/// Full path of a file in the Windows folder (where explorer.exe lives).
pub fn windows_dir(file: &str) -> std::path::PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32)
    } as usize;
    let dir = if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { "C:\\Windows".into() };
    std::path::Path::new(&dir).join(file)
}

/// The performance counter now (ticks) and its ticks per millisecond: the clock PresentMon's
/// `--qpc_time` stamps frames with.
pub fn qpc_now() -> (u64, f64) {
    use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut t, mut f) = (0i64, 0i64);
    unsafe {
        QueryPerformanceCounter(&mut t);
        QueryPerformanceFrequency(&mut f);
    }
    (t.max(0) as u64, (f.max(1) as f64) / 1000.0)
}
