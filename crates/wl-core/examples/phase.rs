//! Do stutter frames line up with the recorder's own sampling ticks?
use wl_core::model::Record;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = wl_core::format::read_session(std::fs::File::open(&a[1]).unwrap()).unwrap();
    let samples: Vec<f64> = s.records.iter().filter_map(|r| if let Record::Sample(x) = r { Some(x.t_ms) } else { None }).collect();
    let procs: Vec<f64> = s.records.iter().filter_map(|r| if let Record::Procs(x) = r { Some(x.t_ms) } else { None }).collect();
    let frames: Vec<(f64, f32)> = s.records.iter().filter_map(|r| if let Record::Frame(f) = r { Some((f.t_ms, f.frame_ms)) } else { None }).collect();
    let mut sorted: Vec<f32> = frames.iter().map(|f| f.1).collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let med = sorted[sorted.len() / 2];
    // Offset of each slow frame's *start* to the previous tick, in 100 ms bins.
    let bins = |ticks: &[f64], period: f64, label: &str| {
        let nb = (period / 100.0) as usize;
        let (mut slow, mut all) = (vec![0u32; nb], vec![0u32; nb]);
        for &(t, ms) in &frames {
            if t > 307_000.0 { continue; }
            let start = t - ms as f64;
            let i = ticks.partition_point(|x| *x <= start);
            if i == 0 { continue; }
            let off = start - ticks[i - 1];
            if off >= period { continue; }
            let b = (off / 100.0) as usize;
            all[b] += 1;
            if ms > 2.5 * med && ms > 20.0 { slow[b] += 1; }
        }
        println!("{label}: slow frames by 100 ms after tick (all frames)");
        for b in 0..nb { println!("  {:4}ms {:4} ({:5})", b * 100, slow[b], all[b]); }
    };
    println!("median {med:.1} ms, frames {}", frames.len());
    bins(&samples, 1000.0, "1 s telemetry");
    bins(&procs, 5000.0, "5 s process snapshot");
}
