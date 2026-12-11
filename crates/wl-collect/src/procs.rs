//! Turning two process-counter snapshots into "who was busy".
use std::collections::HashMap;
use wl_core::model::ProcUsage;

/// Cumulative counters for one process at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcCounters {
    pub pid: u32,
    pub name: String,
    /// Kernel + user time, 100 ns units.
    pub cpu_100ns: u64,
    /// Bytes read + written.
    pub io_bytes: u64,
}

const TOP_EACH: usize = 5;

/// Top 5 by CPU, disk and GPU (deduplicated, busiest CPU first) between `prev` and `cur`.
/// `gpu` is (pid, % of the GPU). CPU % is of the whole machine.
pub fn top_procs(
    prev: &[ProcCounters],
    cur: &[ProcCounters],
    gpu: &[(u32, f32)],
    dt_ms: f64,
    logical_cores: u32,
    exclude_pids: &[u32],
) -> Vec<ProcUsage> {
    if dt_ms <= 0.0 {
        return Vec::new();
    }
    let before: HashMap<u32, &ProcCounters> = prev.iter().map(|p| (p.pid, p)).collect();
    let cpu_capacity = dt_ms * 10_000.0 * logical_cores.max(1) as f64;
    let all: Vec<ProcUsage> = cur
        .iter()
        .filter(|p| p.pid != 0 && !exclude_pids.contains(&p.pid))
        .filter_map(|p| {
            let b = before.get(&p.pid).filter(|b| b.name == p.name)?;
            Some(ProcUsage {
                name: p.name.clone(),
                cpu_pct: (p.cpu_100ns.saturating_sub(b.cpu_100ns) as f64 / cpu_capacity * 100.0) as f32,
                disk_mb_s: (p.io_bytes.saturating_sub(b.io_bytes) as f64 / (dt_ms / 1000.0) / 1_048_576.0) as f32,
                gpu_pct: gpu.iter().find(|(pid, _)| *pid == p.pid).map(|g| g.1).unwrap_or(0.0),
            })
        })
        .collect();
    let mut picked: Vec<usize> = Vec::new();
    let keys: [fn(&ProcUsage) -> f32; 3] = [|u| u.cpu_pct, |u| u.disk_mb_s, |u| u.gpu_pct];
    for key in keys {
        let mut idx: Vec<usize> = (0..all.len()).filter(|&i| key(&all[i]) > 0.0).collect();
        idx.sort_by(|&a, &b| key(&all[b]).total_cmp(&key(&all[a])));
        for i in idx.into_iter().take(TOP_EACH) {
            if !picked.contains(&i) {
                picked.push(i);
            }
        }
    }
    let mut top: Vec<ProcUsage> = picked.into_iter().map(|i| all[i].clone()).collect();
    top.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct));
    top
}

/// Largest dedicated-video-memory holders from "GPU Process Memory(*)\\Dedicated Usage" instances
/// ("pid_6964_luid_..._phys_0", bytes). One process can have several instances (adapters); they
/// are added up. Pids not in `names` (exited) are dropped.
pub fn vram_top(instances: &[(String, f64)], names: &[ProcCounters], n: usize) -> Vec<wl_core::model::VramUse> {
    let mut per_pid: Vec<(u32, f64)> = Vec::new();
    for (inst, bytes) in instances {
        let Some(pid) = inst.strip_prefix("pid_").and_then(|r| r.split('_').next()).and_then(|p| p.parse::<u32>().ok())
        else {
            continue;
        };
        if !bytes.is_finite() || *bytes <= 0.0 {
            continue;
        }
        match per_pid.iter_mut().find(|p| p.0 == pid) {
            Some(p) => p.1 += bytes,
            None => per_pid.push((pid, *bytes)),
        }
    }
    per_pid.sort_by(|a, b| b.1.total_cmp(&a.1));
    per_pid
        .into_iter()
        .filter_map(|(pid, b)| {
            let name = names.iter().find(|c| c.pid == pid)?.name.clone();
            Some(wl_core::model::VramUse { name, mb: (b / (1024.0 * 1024.0)).round() as u32 })
        })
        .take(n)
        .collect()
}
