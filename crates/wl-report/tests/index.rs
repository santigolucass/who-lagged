use wl_core::analysis::rules::Culprit;
use wl_core::analysis::verdict::Confidence;
use wl_core::text::{t, Key, Lang};
use wl_report::{render_index, IndexEntry};

fn e(dir: &str, game: &str, t: i64) -> IndexEntry {
    IndexEntry { dir_name: dir.into(), game: game.into(), started_at_unix_ms: t, duration_s: 600.0, avg_fps: 60.0, top: Some(Culprit::GpuThermal), confidence: Some(Confidence::High), crash: None, insufficient: false }
}

#[test]
fn index_newest_first_and_escaped() {
    let h = render_index(&[e("old", "Old Game", 1_000), e("new", "<b>New</b>", 2_000)], Lang::En);
    let new_pos = h.find("sessions/new/report.html").unwrap();
    let old_pos = h.find("sessions/old/report.html").unwrap();
    assert!(new_pos < old_pos);
    assert!(h.contains("&lt;b&gt;New&lt;/b&gt;"));
    assert!(!h.contains("<b>New</b>"));
    for bad in ["http://", "https://"] {
        assert!(!h.contains(bad));
    }
}

#[test]
fn index_empty() {
    let h = render_index(&[], Lang::PtBr);
    assert!(h.contains(t(Lang::PtBr, Key::HistoryEmpty)));
    assert!(h.contains("lang=\"pt-BR\""));
}
