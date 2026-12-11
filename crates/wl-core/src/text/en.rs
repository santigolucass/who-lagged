use super::{gb, CulpritText, Key};
use crate::analysis::rules::{Culprit, Evidence};
use crate::analysis::verdict::Finding;

pub fn key(k: Key) -> &'static str {
    use Key::*;
    match k {
        VerdictLikely => "Likely cause",
        ConfHigh => "high confidence",
        ConfMedium => "medium confidence",
        ConfLow => "low confidence",
        NoProblems => "No problems found",
        NoProblemsDetail => "The game ran smoothly: no stutters or FPS drops were detected.",
        NotEnoughData => "Not enough data: the session was too short or no frames were recorded.",
        GpuDataUnavailable => "GPU data unavailable (no supported NVIDIA graphics card was found).",
        AvgFps => "avg FPS",
        Low1Fps => "1% low FPS",
        Duration => "Duration",
        Stutters => "Stutters",
        LowFpsPeriods => "FPS drops",
        Crashes => "Crashes",
        WhatYouCanTry => "What you can try",
        WhyItMatters => "Why this causes lag",
        OtherFindings => "Other things we noticed",
        AdvancedDetails => "Advanced details",
        EventTable => "Every problem we found",
        ColTime => "Time",
        ColKind => "Type",
        ColWorstFrame => "Worst frame",
        ColCulprit => "Likely cause",
        ColEvidence => "Evidence",
        SystemSpecs => "Your PC",
        SelfUsage => "Who Lagged?'s own usage",
        CopyForAi => "Copy for AI",
        Copied => "Copied! Paste it into ChatGPT, Claude or another AI assistant.",
        PausedRange => "paused",
        History => "Who Lagged? — session history",
        ReportTruncated => "The recording ended abruptly (the game or PC may have crashed). The report uses everything that was saved.",
        AiPromptIntro => "You are a PC gaming performance expert. Below is a diagnosis from Who Lagged?, a tool that recorded my PC's hardware while I played and detected stutters, FPS drops and crashes. Explain in simple terms what most likely caused the problems, then give me step-by-step fixes ordered from easiest to hardest. If something is unclear, ask me questions before assuming. Answer in English.",
        FpsTimeline => "FPS over the session",
        KindStutter => "Stutter",
        KindLowFps => "FPS drop",
        KindCrash => "Crash",
        ChartGpuTemp => "GPU temperature (°C)",
        ChartGpuClock => "GPU clock (MHz)",
        ChartGpuUtil => "GPU usage (%)",
        ChartVram => "Video memory used (MB)",
        ChartCpu => "Busiest CPU core (%)",
        ChartRam => "Free RAM (MB)",
        ChartDisk => "Game drive busy (%)",
        SpecCpu => "CPU",
        SpecRam => "RAM",
        SpecGpu => "Graphics card",
        SpecDriver => "NVIDIA driver",
        SpecWindows => "Windows build",
        SpecDisplay => "Display",
        SpecPowerPlan => "Power plan",
        SpecGameDrive => "Game drive",
        DriveSsd => "SSD",
        DriveHdd => "Hard drive (HDD)",
        DriveUnknown => "Unknown",
        HistoryEmpty => "No sessions recorded yet. Play a game and the report will show up here.",
        ColGame => "Game",
        ColDate => "Date",
        ColResult => "Result",
        Confidence => "Confidence",
        Legend => "Red marks: stutters. Orange: FPS drops. Black: crashes. Grey: paused.",
        CrashGame => "The game crashed",
        CrashDriver => "The graphics driver crashed",
        CrashPc => "Your PC crashed or restarted",
        CrashHardware => "Windows reported a hardware error",
        CrashCauseLabel => "Likely cause of the crash",
        CrashNoCause => "We didn't see a hardware problem at the moment of the crash, so the game itself or its files are the most likely cause. Update the game and the NVIDIA driver, verify the game files in your launcher, and use Copy for AI to dig deeper.",
        PerformanceHeading => "Stutters and FPS drops",
        ShortSession => "Too short to analyze",
        TrayIdle => "Who Lagged? is waiting for a game",
        TrayPause => "Pause recording",
        TrayResume => "Resume recording",
        TrayOpenLast => "Open last report",
        TrayHistory => "Report history",
        TrayStartWithWindows => "Start with Windows",
        TrayOpenReportOnExit => "Open the report when the game closes",
        TrayLanguage => "Language",
        TrayLangAuto => "Same as Windows",
        TrayNeverTrack => "Don't track this game",
        TrayRecordApp => "Record an open app",
        TrayNoApps => "No open apps",
        TrayOpenFolder => "Open data folder",
        TrayAbout => "About Who Lagged?",
        TrayQuit => "Quit",
        AlreadyRunning => "Who Lagged? is already running. Look for its icon next to the clock.",
        AutostartFailed => "Windows didn't accept the change to \"Start with Windows\", so it was left as it was.",
        NoReportYet => "No reports yet. Play a game and the report opens when you close it.",
        AboutText => "Who Lagged? finds out what made your game lag.\nFree and open source (MIT). Nothing is uploaded: reports stay on this PC.",
    }
}

pub fn culprit(c: Culprit) -> CulpritText {
    use Culprit::*;
    match c {
        GpuThermal => CulpritText {
            title: "Graphics card overheating",
            what: "Your graphics card got too hot and slowed itself down to cool off.",
            why: "When the GPU throttles, it suddenly renders fewer frames, which you feel as stutters and FPS drops.",
            advice: &[
                "Clean the dust from the graphics card fans and heatsink.",
                "Improve case airflow: make sure fans pull air in and push it out, and nothing blocks the vents.",
                "Cap your FPS or lower graphics settings so the card works less hard.",
            ],
        },
        GpuPowerLimit => CulpritText {
            title: "Graphics card hitting its power limit",
            what: "Your graphics card used all the power it is allowed and had to slow down.",
            why: "At the power limit the GPU drops its clock speed, so frame times jump.",
            advice: &[
                "Cap your FPS (in the game or the NVIDIA app) so the card needs less power.",
                "Lower demanding settings such as ray tracing or resolution.",
                "Check that the card's power cables are fully plugged in.",
            ],
        },
        GpuMaxed => CulpritText {
            title: "Graphics card running at its maximum",
            what: "Your graphics card was at full load, so it couldn't produce more frames.",
            why: "The game asks for more than the GPU can draw at these settings, so FPS drops in heavy scenes.",
            advice: &[
                "Lower graphics settings or resolution, starting with shadows and ray tracing.",
                "Turn on DLSS or another upscaler if the game supports it.",
                "Update the NVIDIA driver.",
            ],
        },
        VramFull => CulpritText {
            title: "Video memory full",
            what: "Your graphics card's memory (VRAM) was full.",
            why: "When VRAM runs out, the game has to swap textures through slower system memory, which causes hitches.",
            advice: &[
                "Lower texture quality — it uses the most video memory.",
                "Lower the resolution or turn on DLSS.",
                "Close other apps that use the GPU, like browsers with videos or recording software.",
            ],
        },
        RamFull => CulpritText {
            title: "RAM full, Windows using the disk as memory",
            what: "Your PC ran out of free RAM, so Windows started moving memory to the disk.",
            why: "Reading memory back from the disk is thousands of times slower than RAM, so the game freezes briefly.",
            advice: &[
                "Close browsers, Discord overlays and other heavy apps before playing.",
                "Lower texture quality in the game.",
                "If this keeps happening, adding more RAM is the real fix.",
            ],
        },
        DiskBottleneck => CulpritText {
            title: "Disk too slow or too busy",
            what: "The drive the game is on was fully busy when the game needed to load something.",
            why: "Games stream textures and levels while you play; when the disk can't keep up, the game waits.",
            advice: &[
                "Move the game to an SSD if it's on a hard drive.",
                "Pause downloads, game updates and antivirus scans while playing.",
                "Keep at least 15% of the drive free.",
            ],
        },
        CpuBottleneck => CulpritText {
            title: "Processor (CPU) overloaded",
            what: "Your processor was at its limit while the graphics card was waiting for it.",
            why: "The CPU prepares every frame; when it is maxed out, the GPU sits idle and frames arrive late.",
            advice: &[
                "Close background apps, especially browsers and launchers.",
                "Lower CPU-heavy settings: view distance, crowd density, physics.",
                "Cap your FPS a little below what you usually get, to smooth out frame times.",
            ],
        },
        CpuThrottling => CulpritText {
            title: "Processor slowing down",
            what: "Your processor reduced its speed while under load.",
            why: "This usually means it is too hot or power-limited; a slower CPU delivers frames late.",
            advice: &[
                "Set the Windows power plan to Balanced or High performance (and plug in a laptop).",
                "Check CPU cooling: clean dust and make sure the cooler fan is working.",
                "On laptops, use the manufacturer's performance mode.",
            ],
        },
        BackgroundApp => CulpritText {
            title: "Another app competing with the game",
            what: "Another program suddenly used a lot of CPU or disk while you were playing.",
            why: "Every bit of CPU or disk it takes is time the game has to wait.",
            advice: &[
                "Close the app named below while playing.",
                "Check whether it was running an update or scan, and schedule that for later.",
            ],
        },
        OnIntegratedGpu => CulpritText {
            title: "Game running on the weak built-in graphics",
            what: "The game was not using your NVIDIA card; it ran on the processor's built-in graphics.",
            why: "Built-in graphics are much slower than a dedicated card, so FPS will be low no matter what.",
            advice: &[
                "Open Windows Settings › System › Display › Graphics, pick the game and choose \"High performance\".",
                "Or in the NVIDIA Control Panel › Manage 3D settings › Program settings, choose the NVIDIA processor for the game.",
                "On a laptop, plug in the charger before playing.",
            ],
        },
        DriverOrHardware => CulpritText {
            title: "Graphics driver crash or hardware error",
            what: "The NVIDIA driver crashed or Windows recorded a hardware error.",
            why: "When the driver restarts, the game freezes or closes.",
            advice: &[
                "Install the latest NVIDIA driver (a clean install).",
                "Remove any GPU or memory overclock and test again.",
                "If it keeps happening, check temperatures and the power supply.",
            ],
        },
        Unknown => CulpritText {
            title: "No clear hardware cause",
            what: "We didn't find a hardware problem that lines up with these hitches.",
            why: "Common reasons are the game compiling shaders, loading new areas, or the game itself — not your PC.",
            advice: &[
                "Check for game updates and known performance issues for this game.",
                "Let the game finish compiling shaders on first launch before judging performance.",
                "Use Copy for AI to dig deeper with an assistant.",
            ],
        },
    }
}

pub fn evidence(e: &Evidence) -> String {
    use Evidence::*;
    match e {
        GpuTemp { c } => format!("GPU reached {c} °C"),
        ThermalThrottleFlag => "The GPU slowed itself down because of heat".into(),
        ClockDrop { from_mhz, to_mhz } => format!("GPU clock dropped from {from_mhz} to {to_mhz} MHz"),
        PowerAtLimit { w, limit_w } => format!("GPU drew {w:.0} W of its {limit_w:.0} W limit"),
        PowerCapFlag => "The GPU hit its power limit".into(),
        GpuUtil { pct } => format!("GPU usage {pct}%"),
        VramUsed { used_mb, total_mb } => format!("Video memory {:.1} of {:.1} GB used", gb(*used_mb), gb(*total_mb)),
        VramHolder { name, mb } => format!("{name} was holding {:.1} GB of video memory", gb(*mb)),
        RamAvail { mb, pct } => format!("Only {mb} MB of RAM free ({pct:.0}%)"),
        CommitNearLimit { used_mb, limit_mb } => format!("Memory commit {used_mb} of {limit_mb} MB (near the limit)"),
        HardFaults { per_s, baseline } => {
            format!("Windows read memory back from disk {per_s:.0} times/s (usually {baseline:.0})")
        }
        DiskActive { pct, hdd } => {
            format!("Game drive {pct:.0}% busy{}", if *hdd { " (hard drive)" } else { "" })
        }
        DiskQueue { q } => format!("{q:.1} disk requests waiting"),
        CpuMaxCore { pct } => format!("Busiest CPU core at {pct:.0}%"),
        CpuTotal { pct } => format!("Total CPU usage {pct:.0}%"),
        CpuPerf { pct, baseline } => format!("CPU speed fell to {pct:.0}% (usually {baseline:.0}%)"),
        BackgroundProc { name, cpu_pct, disk_mb_s, gpu_pct } => {
            if *gpu_pct >= 20.0 && *gpu_pct >= *cpu_pct {
                format!("{name} was using {gpu_pct:.0}% of the GPU")
            } else if *cpu_pct >= 15.0 {
                format!("{name} was using {cpu_pct:.0}% CPU")
            } else {
                format!("{name} was reading/writing {disk_mb_s:.0} MB/s on disk")
            }
        }
        DriverReset => "The NVIDIA driver crashed and restarted".into(),
        HardwareError => "Windows logged a hardware error".into(),
    }
}

pub fn finding(f: &Finding) -> String {
    match f {
        Finding::OnIntegratedGpu => "The game ran on the built-in graphics instead of your NVIDIA card.".into(),
        Finding::GameCrashed { exception_code: Some(c) } => format!("The game crashed (error code 0x{c:08X})."),
        Finding::GameCrashed { exception_code: None } => "The game crashed.".into(),
        Finding::DriverReset => "The NVIDIA driver crashed and restarted during the session.".into(),
        Finding::HardwareError => "Windows logged a hardware error during the session.".into(),
        Finding::PcCrashed => "The whole PC crashed or restarted during the session.".into(),
        Finding::GpuDataUnavailable => key(Key::GpuDataUnavailable).into(),
        Finding::Truncated => key(Key::ReportTruncated).into(),
        Finding::BackgroundGpu { name, avg_pct } => format!("{name} used about {avg_pct:.0}% of your GPU while you played."),
        Finding::BackgroundVram { name, avg_mb } => {
            format!("{name} kept about {:.1} GB of your video memory in use while you played.", gb(*avg_mb))
        }
    }
}
