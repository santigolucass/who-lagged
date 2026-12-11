use wl_core::format::{read_session, FormatError, SessionWriter};
use wl_core::model::*;

pub fn header() -> SessionHeader {
    SessionHeader {
        format_version: wl_core::model::FORMAT_VERSION,
        app_version: "0.1.0".into(),
        game: GameInfo { exe: "Overwatch.exe".into(), display_name: "Overwatch".into() },
        started_at_unix_ms: 1_797_000_000_000,
        utc_offset_min: 0,
        specs: SystemSpecs {
            cpu_model: "Test CPU".into(),
            logical_cores: 16,
            physical_cores: 8,
            ram_total_mb: 32768,
            ram_speed_mhz: Some(6000),
            gpu: Some(GpuSpecs {
                name: "NVIDIA GeForce RTX 5070".into(),
                vram_total_mb: 12288,
                driver_version: "590.00".into(),
                pcie_gen: Some(5),
                pcie_width: Some(16),
            }),
            windows_build: "26100".into(),
            refresh_hz: Some(165),
            power_plan: Some("Balanced".into()),
            game_drive: DriveKind::Ssd,
        },
    }
}

fn sample(t: f64) -> Sample {
    Sample {
        t_ms: t,
        gpu: Some(GpuSample {
            util_pct: 90, mem_util_pct: 40, vram_used_mb: 6000, temp_c: 70, core_mhz: 2700,
            mem_mhz: 14000, power_w: 220.0, power_limit_w: 250.0, fan_pct: Some(50),
            throttle: ThrottleFlags(ThrottleFlags::SW_THERMAL), game_on_this_gpu: Some(true),
        }),
        cpu_total_pct: 40.0, cpu_max_core_pct: 80.0, cpu_perf_pct: 105.0, ram_avail_mb: 16000,
        commit_used_mb: 20000, commit_limit_mb: 40000, hard_faults_per_s: 3.0,
        disk_active_pct: 4.0, disk_queue: 0.1, game_working_set_mb: 4000,
        self_cpu_pct: 0.2, self_working_set_mb: 9.5,
    }
}

fn all_records() -> Vec<Record> {
    vec![
        Record::Frame(FrameRec { t_ms: 1.0, frame_ms: 6.2, gpu_busy_ms: Some(3.1), displayed: true }),
        Record::Sample(sample(1000.0)),
        Record::Procs(ProcSnapshot { t_ms: 5000.0, top: vec![ProcUsage { name: "chrome.exe".into(), cpu_pct: 12.5, disk_mb_s: 0.5, gpu_pct: 0.0 }] }),
        Record::Marker(Marker { t_ms: 6000.0, kind: MarkerKind::Paused }),
        Record::Marker(Marker { t_ms: 7000.0, kind: MarkerKind::Resumed }),
        Record::Marker(Marker { t_ms: 8000.0, kind: MarkerKind::Crash(CrashKind::GameCrash { exception_code: Some(0xC0000005) }) }),
        Record::Marker(Marker { t_ms: 9000.0, kind: MarkerKind::GameExited { exit_code: Some(-1073741819) } }),
    ]
}

fn write(records: &[Record]) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut w = SessionWriter::new(&mut buf, &header()).unwrap();
        for r in records {
            w.write(r).unwrap();
        }
        w.flush().unwrap();
    }
    buf
}

#[test]
fn roundtrip_all_record_kinds() {
    let recs = all_records();
    let s = read_session(&write(&recs)[..]).unwrap();
    assert_eq!(s.header, header());
    assert_eq!(s.records, recs);
    assert!(!s.truncated);
}

#[test]
fn truncated_tail_keeps_complete_records() {
    let frames: Vec<Record> = (0..3)
        .map(|i| Record::Frame(FrameRec { t_ms: i as f64, frame_ms: 6.0, gpu_busy_ms: None, displayed: true }))
        .collect();
    let mut bytes = write(&frames);
    bytes.truncate(bytes.len() - 5);
    let s = read_session(&bytes[..]).unwrap();
    assert_eq!(s.records, frames[..2].to_vec());
    assert!(s.truncated);
}

#[test]
fn garbage_tail_is_truncation_not_error() {
    let recs = all_records();
    let mut bytes = write(&recs);
    bytes.extend_from_slice(&[0xFF, 0x13, 0x77, 0x01, 0x02, 0x03, 0x04]);
    let s = read_session(&bytes[..]).unwrap();
    assert_eq!(s.records, recs);
    assert!(s.truncated);
}

#[test]
fn bad_magic_is_error() {
    let mut bytes = write(&[]);
    bytes[0] = b'X';
    assert!(matches!(read_session(&bytes[..]), Err(FormatError::BadMagic)));
}

#[test]
fn future_version_is_error() {
    let mut bytes = write(&[]);
    bytes[4..6].copy_from_slice(&(wl_core::model::FORMAT_VERSION + 1).to_le_bytes());
    assert!(matches!(read_session(&bytes[..]), Err(FormatError::UnsupportedVersion(v)) if v == wl_core::model::FORMAT_VERSION + 1));
}

#[test]
fn empty_body_ok() {
    let s = read_session(&write(&[])[..]).unwrap();
    assert!(s.records.is_empty());
    assert!(!s.truncated);
}

#[test]
fn throttle_flag_helpers() {
    assert!(ThrottleFlags(ThrottleFlags::HW_THERMAL).thermal());
    assert!(ThrottleFlags(ThrottleFlags::HW_SLOWDOWN).thermal());
    assert!(ThrottleFlags(ThrottleFlags::SW_POWER_CAP).power());
    assert!(!ThrottleFlags(0x1).thermal());
    assert!(!ThrottleFlags(0x1).power());
}

#[test]
fn append_continues_a_closed_file() {
    use wl_core::model::{CrashKind, Marker, MarkerKind};
    let mut bytes = write(&[]);
    let m = Record::Marker(Marker { t_ms: 5.0, kind: MarkerKind::Crash(CrashKind::DriverReset) });
    {
        let mut w = SessionWriter::append(&mut bytes);
        w.write(&m).unwrap();
        w.flush().unwrap();
    }
    let s = read_session(&bytes[..]).unwrap();
    assert_eq!(s.records.last(), Some(&m));
    assert!(!s.truncated);
}
