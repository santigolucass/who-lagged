use wl_collect::presentmon::{presentmon_args, Clock, PresentMonSource};
use wl_collect::{CollectError, FrameSource};

#[test]
fn args_are_exact() {
    assert_eq!(
        presentmon_args(1234),
        [
            "--process_id", "1234", "--output_stdout", "--terminate_on_proc_exit", "--no_console_stats",
            "--stop_existing_session", "--session_name", "WhoLagged", "--qpc_time"
        ]
    );
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/presentmon/overwatch-2.6.1-excerpt.csv");

    #[test]
    fn spawned_cat_streams_fixture() {
        let mut cmd = Command::new("cat");
        cmd.arg(FIXTURE);
        let mut src = PresentMonSource::spawn(cmd, Clock::since_spawn(0.0)).unwrap();
        let mut frames = Vec::new();
        let start = Instant::now();
        loop {
            match src.drain(&mut frames) {
                Ok(()) => {}
                Err(CollectError::Stopped(_)) => break,
                Err(e) => panic!("{e:?}"),
            }
            assert!(start.elapsed() < Duration::from_secs(5), "never stopped");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(frames.len() >= 1990, "{}", frames.len());
        assert!(frames.windows(2).all(|w| w[0].t_ms <= w[1].t_ms));
    }

    #[test]
    fn missing_exe_is_spawn_error() {
        assert!(PresentMonSource::spawn(Command::new("/nonexistent/presentmon"), Clock::since_spawn(0.0)).is_err());
    }

    #[test]
    fn stop_kills_long_running_child() {
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        let mut src = PresentMonSource::spawn(cmd, Clock::since_spawn(0.0)).unwrap();
        let t = Instant::now();
        src.stop();
        // stop() allows PresentMon STOP_GRACE to exit by itself, then kills it.
        assert!(t.elapsed() < wl_collect::presentmon::STOP_GRACE + Duration::from_secs(1));
    }
}

#[cfg(unix)]
mod graceful {
    use std::process::Command;
    use std::time::{Duration, Instant};
    use wl_collect::presentmon::{Clock, PresentMonSource};

    #[test]
    fn stop_waits_for_self_exit_before_killing() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 0.3; echo done > \"$0\"", &std::env::temp_dir().join(format!("pm-graceful-{}", std::process::id())).to_string_lossy()]);
        let mut src = PresentMonSource::spawn(cmd, Clock::since_spawn(0.0)).unwrap();
        let t = Instant::now();
        let killed = src.stop_graceful(Duration::from_secs(2));
        assert!(!killed, "should have exited by itself");
        assert!(t.elapsed() < Duration::from_millis(1500));
        let marker = std::env::temp_dir().join(format!("pm-graceful-{}", std::process::id()));
        assert!(marker.exists());
        let _ = std::fs::remove_file(marker);
    }

    #[test]
    fn stop_kills_after_timeout() {
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        let mut src = PresentMonSource::spawn(cmd, Clock::since_spawn(0.0)).unwrap();
        let t = Instant::now();
        assert!(src.stop_graceful(Duration::from_millis(300)));
        assert!(t.elapsed() < Duration::from_secs(2));
    }
}
