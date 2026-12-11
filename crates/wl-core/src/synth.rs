//! Deterministic synthetic sessions for tests, demos and tuning.
use crate::format::Session;
use crate::model::*;

const JITTER: [f64; 8] = [1.0, 1.03, 0.97, 1.01, 0.99, 1.02, 0.98, 1.0];

type SampleFn = Box<dyn Fn(&mut Sample)>;

pub struct SessionBuilder {
    header: SessionHeader,
    duration_s: f64,
    fps: f64,
    gpu: bool,
    spikes: Vec<(f64, f32)>,
    fps_ranges: Vec<(f64, f64, f64)>,
    sample_fns: Vec<(f64, f64, SampleFn)>,
    procs: Vec<(f64, Vec<ProcUsage>)>,
    markers: Vec<Marker>,
    vram: Vec<(f64, Vec<crate::model::VramUse>)>,
}

pub fn default_sample(t_ms: f64) -> Sample {
    Sample {
        t_ms,
        gpu: Some(GpuSample {
            util_pct: 70,
            mem_util_pct: 35,
            vram_used_mb: 4000,
            temp_c: 65,
            core_mhz: 1800,
            mem_mhz: 14000,
            power_w: 150.0,
            power_limit_w: 250.0,
            fan_pct: Some(45),
            throttle: ThrottleFlags(0),
            game_on_this_gpu: Some(true),
        }),
        cpu_total_pct: 40.0,
        cpu_max_core_pct: 60.0,
        cpu_perf_pct: 100.0,
        ram_avail_mb: 6000,
        commit_used_mb: 12000,
        commit_limit_mb: 24000,
        hard_faults_per_s: 0.0,
        disk_active_pct: 5.0,
        disk_queue: 0.05,
        game_working_set_mb: 3500,
        self_cpu_pct: 0.3,
        self_working_set_mb: 12.0,
    }
}

pub fn default_header(game: &str) -> SessionHeader {
    SessionHeader {
        format_version: FORMAT_VERSION,
        app_version: "0.1.0".into(),
        game: GameInfo { exe: format!("{}.exe", game.replace(' ', "")), display_name: game.into() },
        started_at_unix_ms: 1_797_000_000_000,
        utc_offset_min: 0,
        specs: SystemSpecs {
            cpu_model: "AMD Ryzen 7 7700".into(),
            logical_cores: 16,
            physical_cores: 8,
            ram_total_mb: 16384,
            ram_speed_mhz: Some(6000),
            gpu: Some(GpuSpecs {
                name: "NVIDIA GeForce RTX 5070".into(),
                vram_total_mb: 12288,
                driver_version: "591.44".into(),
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

pub use crate::model::record_time;

impl SessionBuilder {
    pub fn new(game: &str, duration_s: f64, fps: f64) -> Self {
        SessionBuilder {
            header: default_header(game),
            duration_s,
            fps,
            gpu: true,
            spikes: Vec::new(),
            fps_ranges: Vec::new(),
            sample_fns: Vec::new(),
            procs: Vec::new(),
            markers: Vec::new(),
            vram: Vec::new(),
        }
    }

    pub fn header_mut(mut self, f: impl FnOnce(&mut SessionHeader)) -> Self {
        f(&mut self.header);
        self
    }

    pub fn no_gpu(mut self) -> Self {
        self.gpu = false;
        self.header.specs.gpu = None;
        self
    }

    pub fn frame_spike(mut self, at_s: f64, frame_ms: f32) -> Self {
        self.spikes.push((at_s * 1000.0, frame_ms));
        self
    }

    pub fn fps_between(mut self, from_s: f64, to_s: f64, fps: f64) -> Self {
        self.fps_ranges.push((from_s * 1000.0, to_s * 1000.0, fps));
        self
    }

    pub fn sample_between(mut self, from_s: f64, to_s: f64, f: impl Fn(&mut Sample) + 'static) -> Self {
        self.sample_fns.push((from_s * 1000.0, to_s * 1000.0, Box::new(f)));
        self
    }

    pub fn procs_at(mut self, at_s: f64, top: Vec<ProcUsage>) -> Self {
        self.procs.push((at_s * 1000.0, top));
        self
    }

    pub fn vram_at(mut self, at_s: f64, top: Vec<crate::model::VramUse>) -> Self {
        self.vram.push((at_s * 1000.0, top));
        self
    }

    pub fn marker(mut self, at_s: f64, kind: MarkerKind) -> Self {
        self.markers.push(Marker { t_ms: at_s * 1000.0, kind });
        self
    }

    pub fn build(mut self) -> Session {
        let end = self.duration_s * 1000.0;
        let mut records = Vec::new();

        // Frames.
        self.spikes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut spikes = self.spikes.iter().peekable();
        let mut t = 0.0;
        let mut i = 0usize;
        while t < end {
            let fps = self
                .fps_ranges
                .iter()
                .rev()
                .find(|(a, b, _)| t >= *a && t < *b)
                .map(|r| r.2)
                .unwrap_or(self.fps);
            let mut frame_ms = (1000.0 / fps * JITTER[i % JITTER.len()]) as f32;
            if let Some(&&(at, ms)) = spikes.peek() {
                if t + ms as f64 >= at {
                    frame_ms = ms;
                    spikes.next();
                }
            }
            t += frame_ms as f64;
            i += 1;
            if t > end {
                break;
            }
            records.push(Record::Frame(FrameRec { t_ms: t, frame_ms, gpu_busy_ms: None, displayed: true }));
        }

        // Telemetry every second.
        let mut st = 1000.0;
        while st <= end {
            let mut s = default_sample(st);
            if !self.gpu {
                s.gpu = None;
            }
            for (a, b, f) in &self.sample_fns {
                if st >= *a && st <= *b {
                    f(&mut s);
                }
            }
            records.push(Record::Sample(s));
            st += 1000.0;
        }

        // Process snapshots every 5 s; explicit ones replace the default at that time.
        let mut pt = 5000.0;
        while pt <= end {
            if !self.procs.iter().any(|(t, _)| (*t - pt).abs() < 1.0) {
                records.push(Record::Procs(ProcSnapshot {
                    t_ms: pt,
                    top: vec![ProcUsage { name: "explorer.exe".into(), cpu_pct: 0.5, disk_mb_s: 0.1, gpu_pct: 0.0 }],
                }));
            }
            pt += 5000.0;
        }
        for (t, top) in self.procs {
            records.push(Record::Procs(ProcSnapshot { t_ms: t, top }));
        }
        for (t, top) in self.vram {
            records.push(Record::Vram(crate::model::VramSnapshot { t_ms: t, top }));
        }
        for m in self.markers {
            records.push(Record::Marker(m));
        }

        records.sort_by(|a, b| record_time(a).total_cmp(&record_time(b)));
        Session { header: self.header, records, truncated: false }
    }
}

pub const SCENARIOS: &[&str] = &[
    "healthy",
    "gpu-thermal",
    "vram-full",
    "ram-swap",
    "disk-hdd",
    "cpu-bound",
    "background-chrome",
    "integrated-gpu",
    "game-crash",
];

/// Named demo sessions (10 minutes at 60 FPS) for demos and end-to-end tests.
pub fn scenario(name: &str) -> Option<Session> {
    let base = |game: &str| SessionBuilder::new(game, 600.0, 60.0);
    let times: Vec<f64> = (0..8).map(|i| 60.0 + i as f64 * 60.0).collect();
    let with = |mut b: SessionBuilder, f: fn(&mut Sample)| {
        for &at in &times {
            b = b.frame_spike(at, 280.0).sample_between(at - 3.0, at + 1.0, f);
        }
        b
    };
    let s = match name {
        "healthy" => base("Healthy Game").build(),
        "gpu-thermal" => with(base("Cyberpunk 2077"), |s| {
            let g = s.gpu.as_mut().unwrap();
            g.throttle = ThrottleFlags(ThrottleFlags::HW_THERMAL);
            g.temp_c = 87;
            g.core_mhz = 1500;
        })
        .build(),
        "vram-full" => {
            let mut b = base("Texture Heavy");
            for &at in &times {
                b = b
                    .frame_spike(at, 280.0)
                    .sample_between(at - 3.0, at - 1.5, |s| s.gpu.as_mut().unwrap().vram_used_mb = 11800)
                    .sample_between(at - 1.4, at + 1.0, |s| s.gpu.as_mut().unwrap().vram_used_mb = 12200);
            }
            b.build()
        }
        "ram-swap" => with(base("Open World"), |s| {
            s.ram_avail_mb = 700;
            s.hard_faults_per_s = 450.0;
        })
        .build(),
        "disk-hdd" => with(base("Streaming Game").header_mut(|h| h.specs.game_drive = DriveKind::Hdd), |s| {
            s.disk_active_pct = 99.0;
            s.disk_queue = 3.5;
        })
        .build(),
        "cpu-bound" => with(base("Strategy Sim"), |s| {
            s.cpu_max_core_pct = 99.0;
            s.cpu_total_pct = 70.0;
            s.gpu.as_mut().unwrap().util_pct = 50;
        })
        .build(),
        "background-chrome" => {
            let mut b = base("Shooter");
            for &at in &times {
                b = b.frame_spike(at, 280.0).procs_at(
                    at,
                    vec![ProcUsage { name: "chrome.exe".into(), cpu_pct: 45.0, disk_mb_s: 2.0, gpu_pct: 0.0 }],
                );
            }
            b.build()
        }
        "integrated-gpu" => base("Laptop Game")
            .fps_between(0.0, 600.0, 24.0)
            .frame_spike(200.0, 300.0)
            .sample_between(0.0, 600.0, |s| {
                let g = s.gpu.as_mut().unwrap();
                g.game_on_this_gpu = Some(false);
                g.util_pct = 2;
            })
            .build(),
        "game-crash" => base("Crashy Game")
            .frame_spike(120.0, 280.0)
            .frame_spike(300.0, 280.0)
            .marker(598.0, MarkerKind::Crash(CrashKind::GameCrash { exception_code: Some(0xC0000005) }))
            .marker(599.0, MarkerKind::GameExited { exit_code: Some(-1073741819) })
            .build(),
        _ => return None,
    };
    Some(s)
}
