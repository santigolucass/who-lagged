//! The self-contained HTML report.
use crate::ai::{ai_text, confidence_text, drive_text};
use crate::svg::{fps_timeline_svg, metric_chart_svg, timeline_top_fps};
use std::fmt::Write;
use wl_core::analysis::rules::Culprit;
use wl_core::analysis::verdict::Finding;
use wl_core::analysis::{Analysis, EventKind};
use wl_core::format::Session;
use wl_core::model::{Record, Sample};
use wl_core::text::{
    crash_key,     culprit_text, event_kind_text, evidence_text, explained_sentence, finding_text, fmt_clock, fmt_duration,
    self_usage_sentence, t, Key, Lang,
};

const MAX_TABLE_ROWS: usize = 300;

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

/// "2026-12-11 21:04" (UTC; the app stores local-adjusted time when it has it).
pub fn date_label(unix_ms: i64) -> String {
    let (y, m, d, h, mi) = wl_core::retention::civil(unix_ms);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}")
}

pub(crate) const CSS: &str = r#"
:root{--bg:#eceff4;--panel:#fff;--ink:#18212f;--muted:#5a6577;--line:#d3d9e2;--tag:#f5c518;--tag-ink:#1d1a05;--red:#d7263d;--orange:#ef8a17;--fps:#2459c7;--paused:#c3cad6;
--display:Bahnschrift,"DIN Alternate","Arial Narrow",system-ui,sans-serif;--body:"Segoe UI",system-ui,-apple-system,sans-serif}
@media (prefers-color-scheme:dark){:root{--bg:#121a27;--panel:#1a2435;--ink:#e7ebf1;--muted:#9aa6b8;--line:#2c3850;--fps:#7aa7ff;--paused:#334058}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--ink);font:16px/1.55 var(--body)}
main{max-width:980px;margin:0 auto;padding:28px 20px 60px}
header.top{display:flex;gap:16px;align-items:flex-start;justify-content:space-between;flex-wrap:wrap}
.game{font:600 22px/1.2 var(--display);margin:0}
.meta{color:var(--muted);margin:2px 0 0}
button.copy{font:600 15px var(--display);letter-spacing:.02em;background:var(--ink);color:var(--bg);border:0;border-radius:6px;padding:10px 16px;cursor:pointer}
button.copy:focus-visible,summary:focus-visible{outline:3px solid var(--tag);outline-offset:2px}
.copied{color:var(--muted);font-size:14px;margin:6px 0 0}
.verdict{display:grid;grid-template-columns:auto 1fr;gap:22px;margin:34px 0 8px;align-items:start}
.marker.crash{background:var(--red);color:#fff;font-size:34px;align-items:center;padding:0}
h2.big{font:700 clamp(24px,3.6vw,34px)/1.1 var(--display);margin:4px 0 10px}
.marker{width:92px;height:84px;background:var(--tag);color:var(--tag-ink);clip-path:polygon(18% 0,82% 0,100% 100%,0 100%);display:flex;align-items:flex-end;justify-content:center;padding-bottom:12px;font:700 26px/1 var(--display)}
.label{color:var(--muted);margin:0;font-size:15px}
h1{font:700 clamp(30px,5.4vw,54px)/1.02 var(--display);font-stretch:condensed;margin:4px 0 10px;letter-spacing:-.01em}
.conf{display:inline-block;font-size:14px;border:1px solid var(--line);border-radius:999px;padding:1px 10px;color:var(--muted)}
.lead{font-size:18px;max-width:62ch;margin:10px 0 4px}
.why{color:var(--muted);max-width:66ch;margin:0}
.try{max-width:66ch;margin:18px 0 0;padding-left:20px}
.try li{margin:4px 0}
h2{font:600 19px/1.3 var(--display);margin:34px 0 10px}
.strip{background:var(--panel);border:1px solid var(--line);border-radius:8px;padding:14px 14px 8px}
svg{display:block;width:100%}
svg.timeline{height:170px}svg.metric{height:90px}
.fps,.line{fill:none;stroke:var(--fps);stroke-width:1.6;vector-effect:non-scaling-stroke}
.median{stroke:var(--muted);stroke-dasharray:4 4;vector-effect:non-scaling-stroke}
.stutter{stroke:var(--red);stroke-width:2.5;vector-effect:non-scaling-stroke}
.crash{stroke:var(--ink);stroke-width:2.5;vector-effect:non-scaling-stroke}
rect.drop{fill:var(--orange);opacity:.28}rect.paused{fill:var(--paused);opacity:.6}
.axis{fill:var(--muted);font:11px var(--body)}
.legend{color:var(--muted);font-size:13px;margin:6px 0 0}
.stats{display:flex;flex-wrap:wrap;gap:10px 28px;margin:16px 0 0;padding:0;list-style:none}
.stats b{font:700 24px var(--display);display:block}
.stats span{color:var(--muted);font-size:14px}
.notes li{margin:4px 0}
.warn{border-left:4px solid var(--orange);padding:8px 12px;background:var(--panel);border-radius:4px}
details{margin-top:36px;border-top:1px solid var(--line);padding-top:10px}
summary{font:600 19px var(--display);cursor:pointer}
table{border-collapse:collapse;width:100%;font-size:14px;margin-top:8px}
th,td{text-align:left;vertical-align:top;padding:6px 8px;border-bottom:1px solid var(--line)}
th{color:var(--muted);font-weight:600}
.charts{display:grid;grid-template-columns:repeat(auto-fit,minmax(280px,1fr));gap:12px}
.charts figure{margin:0;background:var(--panel);border:1px solid var(--line);border-radius:8px;padding:10px}
figcaption{font-size:13px;color:var(--muted);margin-bottom:4px;display:flex;justify-content:space-between;gap:8px}
.strip{position:relative}.scale{position:absolute;left:18px;top:12px;bottom:58px;display:flex;flex-direction:column;justify-content:space-between;font-size:11px;color:var(--muted);pointer-events:none}
.ticks{display:flex;justify-content:space-between;font-size:11px;color:var(--muted)}
dl.specs{display:grid;grid-template-columns:max-content 1fr;gap:4px 18px;margin:0}
dl.specs dt{color:var(--muted)}dl.specs dd{margin:0}
textarea.ai{position:absolute;left:-9999px;width:1px;height:1px}
@media (max-width:560px){.verdict{grid-template-columns:1fr}.marker{width:72px;height:66px;font-size:20px}}
"#;

const JS: &str = r#"
document.getElementById('copy').addEventListener('click',async function(){
 var a=document.getElementById('ai');var ok=false;
 try{await navigator.clipboard.writeText(a.value);ok=true}catch(e){}
 if(!ok){a.select();try{ok=document.execCommand('copy')}catch(e){}}
 document.getElementById('copied').hidden=!ok;
});
"#;

/// Evidence line from the matching event that lost the most time.
fn push_evidence(o: &mut String, a: &Analysis, lang: Lang, pick: impl Fn(&wl_core::analysis::Event) -> bool) {
    let best = a.events.iter().filter(|e| pick(e)).max_by(|x, y| x.lost_ms.total_cmp(&y.lost_ms));
    if let Some(e) = best {
        let ev: Vec<String> = e.culprits.first().map(|c| c.evidence.iter().map(|x| escape(&evidence_text(lang, x))).collect()).unwrap_or_default();
        if !ev.is_empty() {
            let _ = write!(o, "<p class=\"why\">{}.</p>", ev.join(" · "));
        }
    }
}

fn push_advice(o: &mut String, lang: Lang, advice: &[&str]) {
    let _ = write!(o, "<h2>{}</h2><ul class=\"try\">", t(lang, Key::WhatYouCanTry));
    for adv in advice {
        let _ = write!(o, "<li>{adv}</li>");
    }
    o.push_str("</ul>");
}

fn samples(s: &Session) -> Vec<&Sample> {
    s.records.iter().filter_map(|r| if let Record::Sample(x) = r { Some(x) } else { None }).collect()
}

pub fn render_html(s: &Session, a: &Analysis, lang: Lang) -> String {
    let h = &s.header;
    let sum = &a.summary;
    let mut o = String::with_capacity(64 * 1024);
    let _ = write!(
        o,
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{} — Who Lagged?</title><style>{CSS}</style></head><body><main>",
        lang.code(),
        escape(&h.game.display_name)
    );

    // Header.
    let _ = write!(
        o,
        "<header class=\"top\"><div><p class=\"game\">{}</p><p class=\"meta\">{} · {} {}</p></div><div><button class=\"copy\" id=\"copy\" type=\"button\">{}</button><p class=\"copied\" id=\"copied\" hidden>{}</p></div></header>",
        escape(&h.game.display_name),
        date_label(h.local_start_ms()),
        t(lang, Key::Duration),
        fmt_duration(lang, sum.duration_s),
        t(lang, Key::CopyForAi),
        t(lang, Key::Copied)
    );

    // Crash first: it is the most serious thing that can happen in a session.
    let problems: Vec<_> = a.events.iter().filter(|e| e.lost_ms > 0.0).collect();
    let crashed = a.verdict.crash.is_some();
    if let Some(c) = &a.verdict.crash {
        let _ = write!(o, "<section class=\"verdict\"><div class=\"marker crash\">&#x2715;</div><div>");
        if c.culprit != Culprit::Unknown {
            let ct = culprit_text(lang, c.culprit);
            let _ = write!(o, "<p class=\"label\">{}: {}</p><h1>{}</h1><p class=\"lead\">{}</p>", t(lang, Key::CrashCauseLabel), ct.title, t(lang, crash_key(&c.kind)), ct.what);
            push_evidence(&mut o, a, lang, |e| matches!(e.kind, EventKind::Crash(_)) && e.start_ms == c.t_ms);
            let _ = write!(o, "<p class=\"why\"><b>{}:</b> {}</p>", t(lang, Key::WhyItMatters), ct.why);
            push_advice(&mut o, lang, ct.advice);
        } else {
            let _ = write!(o, "<h1>{}</h1><p class=\"lead\">{}</p>", t(lang, crash_key(&c.kind)), t(lang, Key::CrashNoCause));
        }
        o += "</div></section>";
    }

    // Performance verdict (an <h2> under a crash headline, otherwise the page's <h1>).
    let (hx, hx_end) = if crashed { ("<h2 class=\"big\">", "</h2>") } else { ("<h1>", "</h1>") };
    if crashed {
        let _ = write!(o, "<h2>{}</h2>", t(lang, Key::PerformanceHeading));
    }
    match a.verdict.top {
        _ if sum.insufficient => {
            if !crashed {
                let _ = write!(o, "<section class=\"verdict\"><div class=\"marker\">?</div><div>{hx}{}{hx_end}</div></section>", t(lang, Key::NotEnoughData));
            }
        }
        None if crashed => {
            let _ = write!(o, "<p class=\"lead\">{}</p>", t(lang, Key::NoProblemsDetail));
        }
        None => {
            let _ = write!(o, "<section class=\"verdict\"><div class=\"marker\">0</div><div>{hx}{}{hx_end}<p class=\"lead\">{}</p></div></section>", t(lang, Key::NoProblems), t(lang, Key::NoProblemsDetail));
        }
        Some(top) => {
            let ct = culprit_text(lang, top);
            let explained = a.verdict.ranked.iter().find(|r| r.culprit == top).map(|r| r.events).unwrap_or(0);
            let total = problems.len() as u32;
            let marker = if top == Culprit::OnIntegratedGpu || top == Culprit::Unknown { "!".to_string() } else { format!("{explained}/{total}") };
            let conf = a.verdict.confidence.map(|c| format!(" <span class=\"conf\">{}</span>", confidence_text(lang, c))).unwrap_or_default();
            let _ = write!(o, "<section class=\"verdict\"><div class=\"marker\">{marker}</div><div><p class=\"label\">{}{conf}</p>{hx}{}{hx_end}", t(lang, Key::VerdictLikely), ct.title);
            let _ = write!(o, "<p class=\"lead\">{}", ct.what);
            if top != Culprit::Unknown && top != Culprit::OnIntegratedGpu && total > 0 {
                let _ = write!(o, " {}", explained_sentence(lang, explained, total));
            }
            o += "</p>";
            push_evidence(&mut o, a, lang, |e| e.lost_ms > 0.0 && e.culprits.first().is_some_and(|c| c.culprit == top));
            let _ = write!(o, "<p class=\"why\"><b>{}:</b> {}</p>", t(lang, Key::WhyItMatters), ct.why);
            push_advice(&mut o, lang, ct.advice);
            o += "</div></section>";
        }
    }

    // Timeline + stats.
    let count = |f: fn(&EventKind) -> bool| a.events.iter().filter(|e| f(&e.kind)).count();
    let _ = write!(o, "<h2>{}</h2><div class=\"strip\"><div class=\"scale\"><span>{:.0} FPS</span><span>0</span></div>{}<div class=\"ticks\"><span>00:00</span><span>{}</span></div><p class=\"legend\">{}</p></div>", t(lang, Key::FpsTimeline), timeline_top_fps(s, a), fps_timeline_svg(s, a, 1000, 170), fmt_clock(sum.duration_s * 1000.0), t(lang, Key::Legend));
    let _ = write!(
        o,
        "<ul class=\"stats\"><li><b>{:.0}</b><span>{}</span></li><li><b>{:.0}</b><span>{}</span></li><li><b>{}</b><span>{}</span></li><li><b>{}</b><span>{}</span></li><li><b>{}</b><span>{}</span></li></ul>",
        sum.avg_fps,
        t(lang, Key::AvgFps),
        sum.p1_low_fps,
        t(lang, Key::Low1Fps),
        count(|k| matches!(k, EventKind::Stutter)),
        t(lang, Key::Stutters),
        count(|k| matches!(k, EventKind::LowFps)),
        t(lang, Key::LowFpsPeriods),
        count(|k| matches!(k, EventKind::Crash(_))),
        t(lang, Key::Crashes)
    );

    // Other findings.
    let others: Vec<_> = a.verdict.ranked.iter().filter(|r| Some(r.culprit) != a.verdict.top).take(3).collect();
    if !a.findings.is_empty() || !others.is_empty() {
        let _ = write!(o, "<h2>{}</h2><ul class=\"notes\">", t(lang, Key::OtherFindings));
        for f in &a.findings {
            let cls = if matches!(f, Finding::Truncated | Finding::GameCrashed { .. } | Finding::PcCrashed) { " class=\"warn\"" } else { "" };
            let _ = write!(o, "<li{cls}>{}</li>", escape(&finding_text(lang, f)));
        }
        for r in others {
            let _ = write!(o, "<li>{} ({}×)</li>", culprit_text(lang, r.culprit).title, r.events);
        }
        o += "</ul>";
    }

    // Advanced.
    let _ = write!(o, "<details><summary>{}</summary>", t(lang, Key::AdvancedDetails));
    if !a.events.is_empty() {
        let _ = write!(
            o,
            "<h2>{}</h2><table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
            t(lang, Key::EventTable),
            t(lang, Key::ColTime),
            t(lang, Key::ColKind),
            t(lang, Key::ColWorstFrame),
            t(lang, Key::ColCulprit),
            t(lang, Key::ColEvidence)
        );
        for e in a.events.iter().take(MAX_TABLE_ROWS) {
            let c = e.culprits.first();
            let ev: Vec<String> = c.map(|c| c.evidence.iter().map(|x| escape(&evidence_text(lang, x))).collect()).unwrap_or_default();
            let worst = if matches!(e.kind, EventKind::Crash(_)) { "—".into() } else { format!("{:.0} ms", e.worst_frame_ms) };
            let _ = write!(
                o,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                fmt_clock(e.start_ms),
                event_kind_text(lang, &e.kind),
                worst,
                c.map(|c| culprit_text(lang, c.culprit).title).unwrap_or(""),
                ev.join("<br>")
            );
        }
        o += "</tbody></table>";
    }

    let smp = samples(s);
    let end = sum.duration_s * 1000.0;
    let chart = |o: &mut String, key: Key, pts: Vec<(f64, f32)>, unit: &str| {
        let pts: Vec<(f64, f32)> = pts.into_iter().filter(|p| p.0 >= 0.0 && p.0 <= end).collect();
        let svg = metric_chart_svg(&pts, 600, 90, end);
        if !svg.is_empty() {
            let vals = pts.iter().map(|p| p.1).filter(|v| v.is_finite());
            let (lo, hi) = vals.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            let _ = write!(o, "<figure><figcaption>{}<span>{lo:.0}–{hi:.0} {unit}</span></figcaption>{svg}</figure>", t(lang, key));
        }
    };
    o += "<div class=\"charts\">";
    let has_gpu = smp.iter().any(|x| x.gpu.is_some());
    if has_gpu {
        let g = |f: fn(&wl_core::model::GpuSample) -> f32| -> Vec<(f64, f32)> {
            smp.iter().filter_map(|x| x.gpu.as_ref().map(|gg| (x.t_ms, f(gg)))).collect()
        };
        chart(&mut o, Key::ChartGpuTemp, g(|x| x.temp_c as f32), "°C");
        chart(&mut o, Key::ChartGpuClock, g(|x| x.core_mhz as f32), "MHz");
        chart(&mut o, Key::ChartGpuUtil, g(|x| x.util_pct as f32), "%");
        chart(&mut o, Key::ChartVram, g(|x| x.vram_used_mb as f32), "MB");
    }
    chart(&mut o, Key::ChartCpu, smp.iter().map(|x| (x.t_ms, x.cpu_max_core_pct)).collect(), "%");
    chart(&mut o, Key::ChartRam, smp.iter().map(|x| (x.t_ms, x.ram_avail_mb as f32)).collect(), "MB");
    chart(&mut o, Key::ChartDisk, smp.iter().map(|x| (x.t_ms, x.disk_active_pct)).collect(), "%");
    o += "</div>";
    if !has_gpu && !a.findings.contains(&Finding::GpuDataUnavailable) {
        let _ = write!(o, "<p>{}</p>", t(lang, Key::GpuDataUnavailable));
    }

    // Specs.
    let sp = &h.specs;
    let _ = write!(o, "<h2>{}</h2><dl class=\"specs\">", t(lang, Key::SystemSpecs));
    let mut row = |k: Key, v: String| {
        let _ = write!(o, "<dt>{}</dt><dd>{}</dd>", t(lang, k), escape(&v));
    };
    row(Key::SpecCpu, format!("{} ({}C/{}T)", sp.cpu_model, sp.physical_cores, sp.logical_cores));
    row(Key::SpecRam, format!("{:.0} GB{}", sp.ram_total_mb as f32 / 1024.0, sp.ram_speed_mhz.map(|m| format!(" @ {m} MT/s")).unwrap_or_default()));
    match &sp.gpu {
        Some(g) => {
            row(Key::SpecGpu, format!("{} ({:.0} GB)", g.name, g.vram_total_mb as f32 / 1024.0));
            row(Key::SpecDriver, g.driver_version.clone());
        }
        None => row(Key::SpecGpu, t(lang, Key::GpuDataUnavailable).into()),
    }
    row(Key::SpecWindows, sp.windows_build.clone());
    if let Some(hz) = sp.refresh_hz {
        row(Key::SpecDisplay, format!("{hz} Hz"));
    }
    if let Some(p) = &sp.power_plan {
        row(Key::SpecPowerPlan, p.clone());
    }
    row(Key::SpecGameDrive, drive_text(lang, sp.game_drive).into());
    o += "</dl>";
    let _ = write!(o, "<h2>{}</h2><p>{}</p>", t(lang, Key::SelfUsage), self_usage_sentence(lang, a.self_usage.avg_cpu_pct, a.self_usage.max_working_set_mb));
    o += "</details>";

    let _ = write!(o, "<textarea class=\"ai\" id=\"ai\" readonly aria-hidden=\"true\" tabindex=\"-1\">{}</textarea>", escape(&ai_text(h, a, lang)));
    let _ = write!(o, "</main><script>{JS}</script></body></html>");
    o
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndexEntry {
    pub dir_name: String,
    pub game: String,
    pub started_at_unix_ms: i64,
    pub duration_s: f64,
    pub avg_fps: f32,
    pub top: Option<Culprit>,
    pub confidence: Option<wl_core::analysis::verdict::Confidence>,
    pub crash: Option<wl_core::model::CrashKind>,
    pub insufficient: bool,
}

/// The history page, newest session first.
pub fn render_index(entries: &[IndexEntry], lang: Lang) -> String {
    let mut v: Vec<&IndexEntry> = entries.iter().collect();
    v.sort_by(|a, b| b.started_at_unix_ms.cmp(&a.started_at_unix_ms));
    let mut o = String::new();
    let _ = write!(
        o,
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{CSS}</style></head><body><main><h1>{}</h1>",
        lang.code(),
        t(lang, Key::History),
        t(lang, Key::History)
    );
    if v.is_empty() {
        let _ = write!(o, "<p class=\"lead\">{}</p>", t(lang, Key::HistoryEmpty));
    } else {
        let _ = write!(
            o,
            "<table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
            t(lang, Key::ColDate),
            t(lang, Key::ColGame),
            t(lang, Key::Duration),
            t(lang, Key::AvgFps),
            t(lang, Key::ColResult)
        );
        for e in v {
            let result = match e.top {
                _ if e.crash.is_some() => t(lang, crash_key(e.crash.as_ref().unwrap())).to_string(),
                _ if e.insufficient => t(lang, Key::ShortSession).to_string(),
                None => t(lang, Key::NoProblems).to_string(),
                Some(c) => {
                    let conf = e.confidence.map(|c| format!(" ({})", confidence_text(lang, c))).unwrap_or_default();
                    format!("{}{conf}", culprit_text(lang, c).title)
                }
            };
            let _ = write!(
                o,
                "<tr><td><a href=\"sessions/{}/report.html\">{}</a></td><td>{}</td><td>{}</td><td>{:.0}</td><td>{}</td></tr>",
                escape(&e.dir_name),
                date_label(e.started_at_unix_ms),
                escape(&e.game),
                fmt_duration(lang, e.duration_s),
                if e.avg_fps.is_finite() { e.avg_fps } else { 0.0 },
                escape(&result)
            );
        }
        o += "</tbody></table>";
    }
    o += "</main></body></html>";
    o
}
