use std::path::PathBuf;
use std::process::Command;
use wl_core::analysis::rules::Culprit;
use wl_core::text::{culprit_text, t, Key, Lang};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_wl-replay"))
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("wl-replay-test-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

const SCENARIOS: &[(&str, Option<Culprit>)] = &[
    ("healthy", None),
    ("gpu-thermal", Some(Culprit::GpuThermal)),
    ("vram-full", Some(Culprit::VramFull)),
    ("ram-swap", Some(Culprit::RamFull)),
    ("disk-hdd", Some(Culprit::DiskBottleneck)),
    ("cpu-bound", Some(Culprit::CpuBottleneck)),
    ("background-chrome", Some(Culprit::BackgroundApp)),
    ("integrated-gpu", Some(Culprit::OnIntegratedGpu)),
    ("game-crash", None),
];

#[test]
fn demo_then_replay_roundtrip() {
    for (name, culprit) in SCENARIOS {
        let wlg = tmp(&format!("{name}.wlg"));
        let html = tmp(&format!("{name}.html"));
        let st = bin().args(["--demo", name, "-o"]).arg(&wlg).status().unwrap();
        assert!(st.success(), "{name} demo");
        let st = bin().arg(&wlg).arg("-o").arg(&html).status().unwrap();
        assert!(st.success(), "{name} replay");
        let h = std::fs::read_to_string(&html).unwrap();
        match (name, culprit) {
            (_, Some(c)) => {
                let title = culprit_text(Lang::En, *c).title;
                let h1 = &h[h.find("<h1>").unwrap()..h.find("</h1>").unwrap()];
                assert!(h1.contains(title), "{name}: verdict {h1}");
            }
            (&"healthy", None) => assert!(h.contains(t(Lang::En, Key::NoProblems)), "healthy"),
            _ => assert!(h.contains("0xC0000005"), "{name}: crash code shown"),
        }
    }
}

#[test]
fn default_output_beside_input_and_pt() {
    let wlg = tmp("pt.wlg");
    assert!(bin().args(["--demo", "gpu-thermal", "-o"]).arg(&wlg).status().unwrap().success());
    assert!(bin().arg(&wlg).args(["--lang", "pt-br"]).status().unwrap().success());
    let h = std::fs::read_to_string(wlg.with_extension("html")).unwrap();
    assert!(h.contains("lang=\"pt-BR\""));
}

#[test]
fn ai_flag_prints_markdown() {
    let wlg = tmp("ai.wlg");
    assert!(bin().args(["--demo", "gpu-thermal", "-o"]).arg(&wlg).status().unwrap().success());
    let out = bin().arg(&wlg).arg("--ai").output().unwrap();
    assert!(out.status.success());
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.starts_with(t(Lang::En, Key::AiPromptIntro)));
    assert!(s.contains("## Verdict"));
}

#[test]
fn missing_file_exit_1() {
    let out = bin().arg("/definitely/not/here.wlg").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("here.wlg"));
}

#[test]
fn bad_args_exit_2() {
    for args in [vec![], vec!["--demo"], vec!["--demo", "nope", "-o", "x.wlg"], vec!["a.wlg", "--lang", "fr"], vec!["--bogus"]] {
        let out = bin().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn truncated_file_still_renders() {
    let wlg = tmp("trunc.wlg");
    assert!(bin().args(["--demo", "gpu-thermal", "-o"]).arg(&wlg).status().unwrap().success());
    let mut bytes = std::fs::read(&wlg).unwrap();
    bytes.truncate(bytes.len() * 2 / 3);
    std::fs::write(&wlg, bytes).unwrap();
    let html = tmp("trunc.html");
    let out = bin().arg(&wlg).arg("-o").arg(&html).output().unwrap();
    assert!(out.status.success());
    assert!(!out.stderr.is_empty());
    assert!(std::fs::read_to_string(&html).unwrap().contains(t(Lang::En, Key::ReportTruncated)));
}
