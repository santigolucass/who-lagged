use wl_collect::crash::{classify_event, dedupe_crashes, EventRecord};
use wl_core::model::CrashKind;

fn ev(channel: &str, provider: &str, id: u32, data: &[&str]) -> EventRecord {
    EventRecord { channel: channel.into(), provider: provider.into(), event_id: id, level: 2, unix_ms: 1000, data: data.iter().map(|s| s.to_string()).collect() }
}

#[test]
fn app_error_1000_is_game_crash_with_code() {
    let e = ev("Application", "Application Error", 1000, &["Overwatch.exe", "1.0", "0", "ntdll.dll", "10.0", "0", "0xc0000005", "0x1234"]);
    assert_eq!(classify_event(&e, "overwatch.exe"), Some(CrashKind::GameCrash { exception_code: Some(0xC000_0005) }));
    let e2 = ev("Application", "Application Error", 1000, &["Overwatch.exe", "1.0", "0", "x.dll", "1", "0", "c0000409"]);
    assert_eq!(classify_event(&e2, "Overwatch.exe"), Some(CrashKind::GameCrash { exception_code: Some(0xC000_0409) }));
}

#[test]
fn app_error_for_other_exe_ignored() {
    let e = ev("Application", "Application Error", 1000, &["chrome.exe", "1.0", "0", "x.dll", "1", "0", "0xc0000005"]);
    assert_eq!(classify_event(&e, "overwatch.exe"), None);
}

#[test]
fn wer_1001_appcrash_is_game_crash() {
    let e = ev("Application", "Windows Error Reporting", 1001, &["123", "1", "APPCRASH", "Not available", "0", "Overwatch.exe"]);
    assert_eq!(classify_event(&e, "overwatch.exe"), Some(CrashKind::GameCrash { exception_code: None }));
    let other = ev("Application", "Windows Error Reporting", 1001, &["123", "1", "WindowsUpdateFailure", "x", "0", "Overwatch.exe"]);
    assert_eq!(classify_event(&other, "overwatch.exe"), None);
}

#[test]
fn display_4101_is_driver_reset() {
    assert_eq!(classify_event(&ev("System", "Display", 4101, &[]), "g.exe"), Some(CrashKind::DriverReset));
    assert_eq!(classify_event(&ev("System", "nvlddmkm", 153, &[]), "g.exe"), Some(CrashKind::DriverReset));
}

#[test]
fn kernel_power_41_is_pc_crash() {
    assert_eq!(classify_event(&ev("System", "Microsoft-Windows-Kernel-Power", 41, &[]), "g.exe"), Some(CrashKind::PcCrash));
    assert_eq!(
        classify_event(&ev("System", "Microsoft-Windows-WER-SystemErrorReporting", 1001, &[]), "g.exe"),
        Some(CrashKind::PcCrash)
    );
}

#[test]
fn whea_is_hardware_error() {
    assert_eq!(classify_event(&ev("System", "Microsoft-Windows-WHEA-Logger", 17, &[]), "g.exe"), Some(CrashKind::HardwareError));
}

#[test]
fn dedupe_merges_1000_and_1001() {
    let v = vec![
        (1000, CrashKind::GameCrash { exception_code: Some(5) }),
        (3000, CrashKind::GameCrash { exception_code: None }),
        (30_000, CrashKind::DriverReset),
    ];
    assert_eq!(dedupe_crashes(v), vec![(1000, CrashKind::GameCrash { exception_code: Some(5) }), (30_000, CrashKind::DriverReset)]);
}

#[test]
fn event_xml_parsed() {
    use wl_collect::crash::{iso_utc, parse_event_xml, parse_iso_utc};
    let xml = "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Application Error' Guid='{a}'/><EventID Qualifiers='0'>1000</EventID><TimeCreated SystemTime='2026-12-11T18:47:59.1234567Z'/></System><EventData><Data Name='AppName'>Overwatch.exe</Data><Data>1.0</Data><Data/><Data>a&amp;b</Data></EventData></Event>";
    let e = parse_event_xml("Application", xml).unwrap();
    assert_eq!(e.provider, "Application Error");
    assert_eq!(e.event_id, 1000);
    assert_eq!(e.data, vec!["Overwatch.exe", "1.0", "", "a&b"]);
    assert_eq!(iso_utc(e.unix_ms), "2026-12-11T18:47:59.123Z");
    assert_eq!(parse_iso_utc("1970-01-01T00:00:01Z"), Some(1000));
}

#[test]
fn whea_warning_is_not_hardware_error() {
    let mut e = ev("System", "Microsoft-Windows-WHEA-Logger", 17, &[]);
    e.level = 3;
    assert_eq!(classify_event(&e, "g.exe"), None);
    e.level = 2;
    assert_eq!(classify_event(&e, "g.exe"), Some(CrashKind::HardwareError));
}

#[test]
fn pc_crash_has_its_own_query_and_whea_filters_level() {
    let q = wl_collect::crash::crash_queries("2026-12-11T00:00:00.000Z");
    assert_eq!(q.len(), 3);
    assert!(q.iter().any(|(_, x)| x.contains("Kernel-Power") && !x.contains("WHEA")));
    assert!(q.iter().any(|(_, x)| x.contains("WHEA") && x.contains("Level=1 or Level=2")));
}

#[test]
fn event_xml_level_parsed() {
    let xml = "<Event><System><Provider Name='Microsoft-Windows-WHEA-Logger'/><EventID>17</EventID><Level>3</Level><TimeCreated SystemTime='2026-12-11T18:47:59Z'/></System></Event>";
    assert_eq!(wl_collect::crash::parse_event_xml("System", xml).unwrap().level, 3);
}
