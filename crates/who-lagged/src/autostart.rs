//! Start at logon, elevated, without a UAC prompt: a Task Scheduler task with highest privileges.
use std::path::Path;

pub const TASK_NAME: &str = "Who Lagged";

/// `schtasks /Create` from a task XML file (the XML is how battery and time-limit settings are set).
pub fn schtasks_create_args(xml_path: &Path) -> Vec<String> {
    ["/Create", "/TN", TASK_NAME, "/XML", &xml_path.display().to_string(), "/F"].iter().map(|s| s.to_string()).collect()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Logon task for `user`, highest privileges, allowed on battery, no time limit.
pub fn task_xml(exe: &Path, user: &str) -> String {
    let (exe, user) = (xml_escape(&exe.display().to_string()), xml_escape(user));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Who Lagged? at logon.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command></Exec></Actions>
</Task>
"#
    )
}

pub fn schtasks_delete_args() -> Vec<String> {
    ["/Delete", "/TN", TASK_NAME, "/F"].iter().map(|s| s.to_string()).collect()
}

/// Creates or removes the logon task by running schtasks.exe hidden.
#[cfg(windows)]
pub fn set_autostart(on: bool) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let xml_path = std::env::temp_dir().join("who-lagged-task.xml");
    let args = if on {
        let user = format!(
            "{}\\{}",
            std::env::var("USERDOMAIN").unwrap_or_default(),
            std::env::var("USERNAME").unwrap_or_default()
        );
        let xml = task_xml(&std::env::current_exe()?, &user);
        // schtasks reads UTF-16 LE with a BOM.
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(xml.encode_utf16().flat_map(|u| u.to_le_bytes()));
        std::fs::write(&xml_path, bytes)?;
        schtasks_create_args(&xml_path)
    } else {
        schtasks_delete_args()
    };
    let st = std::process::Command::new(crate::sys32("schtasks.exe")).args(args).creation_flags(CREATE_NO_WINDOW).status();
    let _ = std::fs::remove_file(&xml_path);
    let st = st?;
    if st.success() || !on {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("schtasks failed: {st}")))
    }
}
