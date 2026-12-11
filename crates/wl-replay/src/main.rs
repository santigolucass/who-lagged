//! wl-replay: turn a Who Lagged? session file into a report, or write a demo session.
//!
//!   wl-replay <file.wlg> [-o out.html] [--lang en|pt-br] [--ai]
//!   wl-replay --demo <scenario> -o <file.wlg>
use std::path::PathBuf;
use std::process::ExitCode;
use wl_core::analysis::analyze;
use wl_core::format::{read_session, SessionWriter};
use wl_core::synth::{scenario, SCENARIOS};
use wl_core::text::Lang;
use wl_core::thresholds::Thresholds;

const USAGE: &str = "usage:\n  wl-replay <file.wlg> [-o out.html] [--lang en|pt-br] [--ai]\n  wl-replay --demo <scenario> -o <file.wlg>";

enum Cmd {
    Replay { input: PathBuf, out: Option<PathBuf>, lang: Lang, ai: bool },
    Demo { name: String, out: PathBuf },
}

fn parse(args: &[String]) -> Result<Cmd, String> {
    let mut input = None;
    let mut out = None;
    let mut lang = Lang::En;
    let mut ai = false;
    let mut demo = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => out = Some(PathBuf::from(it.next().ok_or("-o needs a path")?)),
            "--lang" => {
                lang = match it.next().map(|s| s.to_ascii_lowercase()).as_deref() {
                    Some("en") => Lang::En,
                    Some("pt-br") | Some("pt") => Lang::PtBr,
                    _ => return Err("--lang must be en or pt-br".into()),
                }
            }
            "--ai" => ai = true,
            "--demo" => demo = Some(it.next().ok_or("--demo needs a scenario")?.clone()),
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s if input.is_none() => input = Some(PathBuf::from(s)),
            s => return Err(format!("unexpected argument {s}")),
        }
    }
    match (demo, input) {
        (Some(name), None) => {
            if !SCENARIOS.contains(&name.as_str()) {
                return Err(format!("unknown scenario {name}; one of: {}", SCENARIOS.join(", ")));
            }
            Ok(Cmd::Demo { name, out: out.ok_or("--demo needs -o <file.wlg>")? })
        }
        (None, Some(input)) => Ok(Cmd::Replay { input, out, lang, ai }),
        _ => Err("give a session file or --demo".into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match cmd {
        Cmd::Demo { name, out } => {
            let s = scenario(&name).expect("validated");
            let res = std::fs::File::create(&out).and_then(|f| {
                let mut w = SessionWriter::new(f, &s.header)?;
                for r in &s.records {
                    w.write(r)?;
                }
                w.flush()
            });
            if let Err(e) = res {
                eprintln!("cannot write {}: {e}", out.display());
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Cmd::Replay { input, out, lang, ai } => {
            let session = match std::fs::File::open(&input).map_err(|e| e.to_string()).and_then(|f| read_session(f).map_err(|e| e.to_string())) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("cannot read {}: {e}", input.display());
                    return ExitCode::from(1);
                }
            };
            if session.truncated {
                eprintln!("note: {} ends abruptly; using every complete record", input.display());
            }
            let a = analyze(&session, &Thresholds::default());
            if ai {
                print!("{}", wl_report::ai_text(&session.header, &a, lang));
                return ExitCode::SUCCESS;
            }
            let out = out.unwrap_or_else(|| input.with_extension("html"));
            if let Err(e) = std::fs::write(&out, wl_report::render_html(&session, &a, lang)) {
                eprintln!("cannot write {}: {e}", out.display());
                return ExitCode::from(1);
            }
            println!("{}", out.display());
            ExitCode::SUCCESS
        }
    }
}
