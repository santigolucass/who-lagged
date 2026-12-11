use std::io::{self, Write};
use std::rc::Rc;
use std::cell::Cell;
use who_lagged::recorder::{RecState, Recorder, Sources};
use wl_collect::fake::{FakeFrames, FakeProcs, FakeTelemetry};
use wl_collect::{CollectError, FrameSource};
use wl_core::analysis::analyze;
use wl_core::format::read_session;
use wl_core::model::{FrameRec, MarkerKind, Record};
use wl_core::synth::default_header;
use wl_core::thresholds::Thresholds;

/// Emits one 16.6 ms frame stamped at the current fake time on every drain.
struct Ticker(Rc<Cell<f64>>);
impl FrameSource for Ticker {
    fn drain(&mut self, out: &mut Vec<FrameRec>) -> Result<(), CollectError> {
        out.push(FrameRec { t_ms: self.0.get(), frame_ms: 16.6, gpu_busy_ms: None, displayed: true });
        Ok(())
    }
    fn stop(&mut self) {}
}

fn sources(frames: Box<dyn FrameSource>, gpu: bool) -> Sources {
    Sources { frames, telemetry: Box::new(FakeTelemetry { gpu }), procs: Box::new(FakeProcs) }
}

fn run(rec: &mut Recorder<Vec<u8>>, from: f64, to: f64, step: f64, now: &Rc<Cell<f64>>) {
    let mut t = from;
    while t <= to {
        now.set(t);
        rec.tick(t).unwrap();
        t += step;
    }
}

#[test]
fn samples_every_second_procs_every_five() {
    let now = Rc::new(Cell::new(0.0));
    let mut rec = Recorder::start(Vec::new(), &default_header("Test Game"), sources(Box::new(Ticker(now.clone())), true)).unwrap();
    run(&mut rec, 0.0, 9999.0, 250.0, &now);
    let s = read_session(&rec.finish(10_000.0, Some(0)).unwrap()[..]).unwrap();
    let samples = s.records.iter().filter(|r| matches!(r, Record::Sample(_))).count();
    let procs = s.records.iter().filter(|r| matches!(r, Record::Procs(_))).count();
    assert!((9..=11).contains(&samples), "{samples}");
    assert!((1..=3).contains(&procs), "{procs}");
}

struct CountingWriter {
    buf: Vec<u8>,
    flushes: Rc<Cell<u32>>,
}
impl Write for CountingWriter {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.flushes.set(self.flushes.get() + 1);
        Ok(())
    }
}

#[test]
fn flushes_at_most_every_five_seconds() {
    let now = Rc::new(Cell::new(0.0));
    let flushes = Rc::new(Cell::new(0));
    let w = CountingWriter { buf: Vec::new(), flushes: flushes.clone() };
    let mut rec = Recorder::start(w, &default_header("Test Game"), sources(Box::new(Ticker(now.clone())), true)).unwrap();
    let start_flushes = flushes.get();
    let mut t = 0.0;
    while t <= 12_000.0 {
        now.set(t);
        rec.tick(t).unwrap();
        t += 100.0;
    }
    assert!(flushes.get() - start_flushes <= 3, "{}", flushes.get() - start_flushes);
}

#[test]
fn pause_drops_frames_and_marks() {
    let now = Rc::new(Cell::new(0.0));
    let mut rec = Recorder::start(Vec::new(), &default_header("Test Game"), sources(Box::new(Ticker(now.clone())), true)).unwrap();
    run(&mut rec, 0.0, 2900.0, 100.0, &now);
    rec.pause(3000.0);
    assert_eq!(rec.state(), RecState::Paused);
    run(&mut rec, 3000.0, 5900.0, 100.0, &now);
    rec.resume(6000.0);
    run(&mut rec, 6000.0, 9000.0, 100.0, &now);
    let s = read_session(&rec.finish(9100.0, Some(0)).unwrap()[..]).unwrap();
    assert!(!s.records.iter().any(|r| matches!(r, Record::Frame(f) if f.t_ms > 3000.0 && f.t_ms < 6000.0)));
    assert!(s.records.iter().any(|r| matches!(r, Record::Marker(m) if m.kind == MarkerKind::Paused && m.t_ms == 3000.0)));
    assert!(s.records.iter().any(|r| matches!(r, Record::Marker(m) if m.kind == MarkerKind::Resumed && m.t_ms == 6000.0)));
}

#[test]
fn exit_while_paused_finishes() {
    let now = Rc::new(Cell::new(0.0));
    let mut rec = Recorder::start(Vec::new(), &default_header("Test Game"), sources(Box::new(Ticker(now.clone())), true)).unwrap();
    run(&mut rec, 0.0, 5000.0, 100.0, &now);
    rec.pause(5000.0);
    let s = read_session(&rec.finish(8000.0, Some(0)).unwrap()[..]).unwrap();
    assert!(matches!(s.records.last(), Some(Record::Marker(m)) if matches!(m.kind, MarkerKind::GameExited { exit_code: Some(0) })));
    let _ = analyze(&s, &Thresholds::default());
}

#[test]
fn frame_source_error_still_writes_session() {
    let mut f = FakeFrames::default();
    f.batches.push_back(Err(CollectError::Stopped("PresentMon not found".into())));
    let now = Rc::new(Cell::new(0.0));
    let mut rec = Recorder::start(Vec::new(), &default_header("Test Game"), sources(Box::new(f), true)).unwrap();
    run(&mut rec, 0.0, 60_000.0, 500.0, &now);
    assert!(rec.frame_error().is_some());
    let s = read_session(&rec.finish(60_500.0, Some(0)).unwrap()[..]).unwrap();
    assert!(s.records.iter().filter(|r| matches!(r, Record::Sample(_))).count() >= 55);
    assert!(analyze(&s, &Thresholds::default()).summary.insufficient);
}

#[test]
fn recorder_without_gpu() {
    let now = Rc::new(Cell::new(0.0));
    let mut rec = Recorder::start(Vec::new(), &default_header("Test Game"), sources(Box::new(Ticker(now.clone())), false)).unwrap();
    run(&mut rec, 0.0, 40_000.0, 100.0, &now);
    let s = read_session(&rec.finish(40_100.0, Some(0)).unwrap()[..]).unwrap();
    assert!(s.records.iter().all(|r| !matches!(r, Record::Sample(x) if x.gpu.is_some())));
    let a = analyze(&s, &Thresholds::default());
    let html = wl_report::html::render_html(&s, &a, wl_core::text::Lang::En);
    assert!(html.contains("</html>"));
}

#[test]
fn video_memory_snapshot_written_with_process_snapshot() {
    use wl_collect::fake::FakeVramProcs;
    use wl_core::model::VramUse;
    let now = Rc::new(Cell::new(0.0));
    let src = Sources {
        frames: Box::new(Ticker(now.clone())),
        telemetry: Box::new(FakeTelemetry { gpu: true }),
        procs: Box::new(FakeVramProcs(vec![VramUse { name: "python.exe".into(), mb: 11_870 }])),
    };
    let mut rec = Recorder::start(Vec::new(), &default_header("Test Game"), src).unwrap();
    run(&mut rec, 0.0, 9999.0, 250.0, &now);
    let s = read_session(&rec.finish(10_000.0, Some(0)).unwrap()[..]).unwrap();
    let procs = s.records.iter().filter(|r| matches!(r, Record::Procs(_))).count();
    let vram: Vec<_> = s.records.iter().filter_map(|r| if let Record::Vram(v) = r { Some(v) } else { None }).collect();
    assert_eq!(vram.len(), procs);
    assert_eq!(vram[0].top[0].mb, 11_870);
}
