//! System specs, read once per session.
use super::nvml::NvmlGpu;
use super::pdh::drive_letter;
use super::util::{from_wide, logical_cores, wide};
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Ioctl::*;
use windows_sys::Win32::System::Power::{PowerGetActiveScheme, PowerReadFriendlyName};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows_sys::Win32::System::SystemInformation::*;
use windows_sys::Win32::System::IO::DeviceIoControl;
use wl_core::model::{DriveKind, SystemSpecs};

fn reg_string(key: &str, value: &str) -> Option<String> {
    let (k, v) = (wide(key), wide(value));
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    let st = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size)
    };
    (st == 0).then(|| from_wide(&buf).trim().to_string())
}

fn reg_dword(key: &str, value: &str) -> Option<u32> {
    let (k, v) = (wide(key), wide(value));
    let mut d = 0u32;
    let mut size = 4u32;
    let st = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, k.as_ptr(), v.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut d as *mut u32).cast(), &mut size)
    };
    (st == 0).then_some(d)
}

fn physical_cores() -> u16 {
    let mut len = 0u32;
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len) };
    if len == 0 {
        return 0;
    }
    let mut buf = vec![0u8; len as usize];
    if unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, buf.as_mut_ptr().cast(), &mut len) } == 0 {
        return 0;
    }
    let (mut off, mut n) = (0usize, 0u16);
    while off + 8 <= len as usize {
        let item = unsafe { &*(buf.as_ptr().add(off) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX) };
        if item.Size == 0 {
            break;
        }
        n += 1;
        off += item.Size as usize;
    }
    n
}

fn ram_total_mb() -> u32 {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return 0;
    }
    (m.ullTotalPhys / 1_048_576) as u32
}

fn refresh_hz() -> Option<u32> {
    let mut dm: DEVMODEW = unsafe { std::mem::zeroed() };
    dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
    let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut dm) } != 0;
    (ok && dm.dmDisplayFrequency > 1).then_some(dm.dmDisplayFrequency)
}

fn power_plan() -> Option<String> {
    let mut guid = std::ptr::null_mut();
    if unsafe { PowerGetActiveScheme(std::ptr::null_mut(), &mut guid) } != 0 || guid.is_null() {
        return None;
    }
    let mut buf = [0u16; 128];
    let mut size = (buf.len() * 2) as u32;
    let st = unsafe {
        PowerReadFriendlyName(std::ptr::null_mut(), guid, std::ptr::null(), std::ptr::null(), buf.as_mut_ptr().cast(), &mut size)
    };
    unsafe { LocalFree(guid.cast()) };
    (st == 0).then(|| from_wide(&buf))
}

/// SSD or HDD via the volume's seek-penalty property (no admin rights needed for access 0).
pub fn drive_kind(letter: char) -> DriveKind {
    let path = wide(&format!("\\\\.\\{letter}:"));
    let h = unsafe {
        CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut())
    };
    if h == INVALID_HANDLE_VALUE {
        return DriveKind::Unknown;
    }
    let q = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut d: DEVICE_SEEK_PENALTY_DESCRIPTOR = unsafe { std::mem::zeroed() };
    let mut ret = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&q as *const STORAGE_PROPERTY_QUERY).cast(),
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&mut d as *mut DEVICE_SEEK_PENALTY_DESCRIPTOR).cast(),
            std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            &mut ret,
            std::ptr::null_mut(),
        )
    } != 0;
    unsafe { CloseHandle(h) };
    match (ok, d.IncursSeekPenalty) {
        (true, true) => DriveKind::Hdd,
        (true, false) => DriveKind::Ssd,
        _ => DriveKind::Unknown,
    }
}

pub fn system_specs(game_exe_path: &Path, gpu: Option<&NvmlGpu>) -> SystemSpecs {
    let cv = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let build = reg_string(cv, "CurrentBuild").unwrap_or_default();
    let windows_build = match reg_dword(cv, "UBR") {
        Some(ubr) => format!("{build}.{ubr}"),
        None => build,
    };
    SystemSpecs {
        cpu_model: reg_string("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString")
            .unwrap_or_else(|| "Unknown CPU".into()),
        logical_cores: logical_cores() as u16,
        physical_cores: physical_cores(),
        ram_total_mb: ram_total_mb(),
        ram_speed_mhz: None,
        gpu: gpu.and_then(|g| g.specs()),
        windows_build,
        refresh_hz: refresh_hz(),
        power_plan: power_plan(),
        game_drive: drive_letter(game_exe_path).map(drive_kind).unwrap_or(DriveKind::Unknown),
    }
}
