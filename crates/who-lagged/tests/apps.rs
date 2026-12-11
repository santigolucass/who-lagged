use who_lagged::detect::{app_list, TopWindow};

fn tw(pid: u32, exe: &str, title: &str) -> TopWindow {
    TopWindow {
        pid,
        exe: exe.into(),
        exe_path: format!("C:\\Apps\\{exe}"),
        title: title.into(),
        visible: true,
        tool_window: false,
        owned: false,
        cloaked: false,
    }
}

#[test]
fn only_real_app_windows_one_per_process_sorted() {
    let mut hidden = tw(5, "svc.exe", "Hidden");
    hidden.visible = false;
    let mut tool = tw(6, "overlay.exe", "Overlay");
    tool.tool_window = true;
    let mut dialog = tw(7, "dlg.exe", "Save as");
    dialog.owned = true;
    let mut cloaked = tw(8, "calc.exe", "Calculator");
    cloaked.cloaked = true;
    let wins = vec![
        tw(1, "overwatch.exe", "Overwatch"),
        tw(2, "chrome.exe", "YouTube - Google Chrome"),
        tw(2, "chrome.exe", "Second Chrome window"),
        tw(3, "notepad.exe", ""),
        hidden,
        tool,
        dialog,
        cloaked,
        tw(99, "who-lagged.exe", "Who Lagged?"),
        tw(4, "applicationframehost.exe", "Settings"),
        tw(9, "explorer.exe", "Downloads"),
    ];
    let apps = app_list(&wins, 99);
    let pids: Vec<u32> = apps.iter().map(|a| a.pid).collect();
    assert_eq!(pids, vec![1, 2], "{apps:?}");
    assert_eq!(apps[1].title, "YouTube - Google Chrome");
}
