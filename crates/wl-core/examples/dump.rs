//! Prints a session's tail and markers: `cargo run -p wl-core --example dump -- file.wlg [from_s]`.
use wl_core::model::Record;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = wl_core::format::read_session(std::fs::File::open(&a[1]).unwrap()).unwrap();
    let an = wl_core::analysis::analyze(&s, &wl_core::thresholds::Thresholds::default());
    println!("findings: {:?}", an.findings);
    let mut snaps = 0; let mut py = 0; let mut sum = 0.0;
    for r in &s.records { if let Record::Procs(p) = r { snaps += 1; for u in p.top.iter().filter(|u| u.name.eq_ignore_ascii_case("python.exe")) { py += 1; sum += u.gpu_pct; } } }
    println!("snaps {snaps} python {py} avg {:.1}", sum / py.max(1) as f32);
    let from: f64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0.0) * 1000.0;
    let mut nframes = 0;
    for r in &s.records {
        match r {
            Record::Frame(f) if f.t_ms >= from => {
                nframes += 1;
                if f.frame_ms > 30.0 || nframes % 200 == 0 {
                    println!("F {:9.1} {:7.1}ms disp={} gpu={:?}", f.t_ms, f.frame_ms, f.displayed, f.gpu_busy_ms);
                }
            }
            Record::Sample(x) if x.t_ms >= from => println!(
                "S {:9.0} gpu={:?} cpu={:.0}",
                x.t_ms,
                x.gpu.as_ref().map(|g| (g.util_pct, g.power_w, g.power_limit_w, g.core_mhz)),
                x.cpu_total_pct
            ),
            Record::Procs(p) if a.get(3).is_some() => {
                let top: Vec<String> = p.top.iter().filter(|u| u.gpu_pct > 1.0 || u.cpu_pct > 5.0).map(|u| format!("{} c{:.0} g{:.0} d{:.0}", u.name, u.cpu_pct, u.gpu_pct, u.disk_mb_s)).collect();
                println!("P {:9.0} {}", p.t_ms, top.join(" | "));
            }
            Record::Marker(m) => println!("M {:9.0} {:?}", m.t_ms, m.kind),
            _ => {}
        }
    }
}
