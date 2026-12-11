use wl_collect::procs::{top_procs, ProcCounters};

fn p(pid: u32, name: &str, cpu: u64, io: u64) -> ProcCounters {
    ProcCounters { pid, name: name.into(), cpu_100ns: cpu, io_bytes: io }
}

#[test]
fn cpu_share_of_machine() {
    let v = top_procs(&[p(10, "a.exe", 0, 0)], &[p(10, "a.exe", 20_000_000, 0)], &[], 5000.0, 8, &[]);
    assert!((v[0].cpu_pct - 5.0).abs() < 0.01, "{}", v[0].cpu_pct);
}

#[test]
fn disk_rate() {
    let v = top_procs(&[p(10, "a.exe", 0, 0)], &[p(10, "a.exe", 0, 50 * 1_048_576)], &[], 5000.0, 8, &[]);
    assert!((v[0].disk_mb_s - 10.0).abs() < 0.01);
}

#[test]
fn gpu_pct_joined_by_pid() {
    let v = top_procs(&[p(10, "comfyui.exe", 0, 0)], &[p(10, "comfyui.exe", 0, 0)], &[(10, 85.0)], 5000.0, 8, &[]);
    assert_eq!(v[0].gpu_pct, 85.0);
}

#[test]
fn excluded_and_new_pids_skipped() {
    let prev = [p(0, "Idle", 0, 0), p(10, "game.exe", 0, 0)];
    let cur = [p(0, "Idle", 9_000_000, 0), p(10, "game.exe", 9_000_000, 0), p(11, "new.exe", 9_000_000, 0)];
    assert!(top_procs(&prev, &cur, &[], 5000.0, 8, &[10]).is_empty());
}

#[test]
fn at_most_fifteen_entries_dedup() {
    let prev: Vec<_> = (1..=30).map(|i| p(i, &format!("p{i}.exe"), 0, 0)).collect();
    let cur: Vec<_> = (1..=30).map(|i| p(i, &format!("p{i}.exe"), i as u64 * 100_000, (31 - i as u64) * 1_048_576)).collect();
    let gpu: Vec<_> = (1..=30).map(|i| (i, (i % 7) as f32 * 10.0)).collect();
    let v = top_procs(&prev, &cur, &gpu, 5000.0, 8, &[]);
    assert!(v.len() <= 15 && v.len() >= 5, "{}", v.len());
    let mut names: Vec<_> = v.iter().map(|u| u.name.clone()).collect();
    names.dedup();
    assert_eq!(names.len(), v.len());
    assert!(v.windows(2).all(|w| w[0].cpu_pct >= w[1].cpu_pct));
}

#[test]
fn vram_top_from_pdh_instances() {
    use wl_collect::procs::{vram_top, ProcCounters};
    let names = vec![
        ProcCounters { pid: 6964, name: "python.exe".into(), cpu_100ns: 0, io_bytes: 0 },
        ProcCounters { pid: 1264, name: "dwm.exe".into(), cpu_100ns: 0, io_bytes: 0 },
        ProcCounters { pid: 13380, name: "chrome.exe".into(), cpu_100ns: 0, io_bytes: 0 },
    ];
    let gb = 1024.0 * 1024.0 * 1024.0;
    let inst = vec![
        ("pid_1264_luid_0x00000000_0x0000ff90_phys_0".to_string(), 8.85 * gb),
        ("pid_6964_luid_0x00000000_0x0000ff90_phys_0".to_string(), 11.0 * gb),
        ("pid_6964_luid_0x00000000_0x0000aa00_phys_0".to_string(), 0.87 * gb),
        ("pid_13380_luid_0x00000000_0x0000ff90_phys_0".to_string(), 0.16 * gb),
        ("pid_999_luid_0x00000000_0x0000ff90_phys_0".to_string(), 0.5 * gb), // exited: no name
        ("garbage".to_string(), gb),
    ];
    let top = vram_top(&inst, &names, 2);
    assert_eq!(top.len(), 2);
    assert_eq!((top[0].name.as_str(), top[0].mb), ("python.exe", 12_155));
    assert_eq!(top[1].name, "dwm.exe");
}
