//! Start at logon, elevated, without a UAC prompt: a Task Scheduler task with highest privileges.
use std::path::Path;

pub const TASK_NAME: &str = "Who Lagged";

pub fn schtasks_create_args(exe: &Path) -> Vec<String> {
    [
        "/Create".to_string(), "/TN".into(), TASK_NAME.into(), "/TR".into(), format!("\"{}\"", exe.display()),
        "/SC".into(), "ONLOGON".into(), "/RL".into(), "HIGHEST".into(), "/F".into(),
    ]
    .to_vec()
}

pub fn schtasks_delete_args() -> Vec<String> {
    ["/Delete", "/TN", TASK_NAME, "/F"].iter().map(|s| s.to_string()).collect()
}

/// Creates or removes the logon task by running schtasks.exe hidden.
#[cfg(windows)]
pub fn set_autostart(on: bool) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let args = if on { schtasks_create_args(&std::env::current_exe()?) } else { schtasks_delete_args() };
    let st = std::process::Command::new("schtasks.exe").args(args).creation_flags(CREATE_NO_WINDOW).status()?;
    if st.success() || !on {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("schtasks failed: {st}")))
    }
}
