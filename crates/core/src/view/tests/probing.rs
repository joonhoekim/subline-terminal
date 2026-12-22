//! What the probe tells of the window.

use super::*;

#[test]
fn the_probe_tells_the_one_pane_beside_the_list_as_its_flat_fields_do() {
    let rig = beside_sidebar(&[]);
    let state = rig.view.probe_state();
    let [pane] = &state.panes[..] else { panic!("one pane: {}", state.panes.len()) };
    assert_eq!((pane.name.as_str(), pane.cols, pane.rows, pane.offset), (state.name.as_str(), state.cols, state.rows, state.offset));
    let (x, y) = (state.origin.0 - state.pad, state.origin.1 - state.pad);
    let near = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| [a.0 - b.0, a.1 - b.1, a.2 - b.2, a.3 - b.3].iter().all(|d| d.abs() < 0.01);
    assert!(x > 0.0, "right of the list");
    assert!(near(pane.rect, (x, y, state.size.0 as f32 - x, state.size.1 as f32 - y)), "the rest of the window, its margin round the cells: {:?}", pane.rect);
    assert_eq!(state.focus, 0);
    let layout = serde_json::to_value(&state.layout).unwrap();
    assert_eq!(layout, serde_json::json!({ "mode": "auto", "tree": 0, "borders": [] }));
}

#[test]
fn a_cursor_that_stops_blinking_while_it_is_off_shows() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.view.focus(true);
    let with = |rig: &mut Rig, blinking| {
        let mut screen = screen(&["$ "], Modes::default());
        screen.cursor.blinking = blinking;
        rig.notice(Notice::Screen(screen));
        rig.view.probe_state().cursor_on
    };
    assert!(with(&mut rig, true));
    rig.view.blink();
    assert!(!rig.view.probe_state().cursor_on, "off for a moment");
    assert!(with(&mut rig, false), "steady: nothing turns it on later");
}

/// One connection to the probe at `path`, which writes `line` when there is one, and the line
/// it is answered with.
fn probe_asked(path: &std::path::Path, line: Option<&str>) -> std::thread::JoinHandle<String> {
    use std::io::{BufRead, BufReader, Write};
    let (path, line) = (path.to_owned(), line.map(str::to_owned));
    std::thread::spawn(move || {
        let mut stream = proto::Stream::connect(&path).expect("the probe listens");
        stream.set_read_timeout(Some(WAIT)).unwrap();
        if let Some(line) = line {
            writeln!(stream, "{line}").unwrap();
        }
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).unwrap();
        answer
    })
}

/// A probe served on a socket of its own, a window with `hello` in it, and the questions the probe passes on.
struct Probed {
    dir: subline_terminal_testkit::Scratch,
    socket: std::path::PathBuf,
    questions: std::sync::mpsc::Receiver<crate::window::probe::Asked>,
    rig: Rig,
}

const WAIT: Duration = Duration::from_secs(10);

fn no_picture(_: &mut View) -> Result<Vec<u8>, String> {
    Err("no frame here".to_owned())
}

fn probed() -> Probed {
    use crate::window::probe;
    let dir = subline_terminal_testkit::Scratch::new("probe");
    let socket = dir.join("probe");
    let (asked, questions) = std::sync::mpsc::channel();
    probe::serve_at(socket.as_os_str(), move |question| drop(asked.send(question)));
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello"], Modes::default());
    Probed { dir, socket, questions, rig }
}

impl Probed {
    /// The line the probe answers `line` with, the window having no picture.
    fn ask(&mut self, line: Option<&str>) -> String {
        let client = probe_asked(&self.socket, line);
        self.questions.recv_timeout(WAIT).unwrap().answer(&mut self.rig.view, Vec::new(), no_picture);
        client.join().unwrap()
    }
}

#[test]
fn the_probe_answers_a_line_the_state_or_another_with_the_state() {
    let mut probe = probed();
    for line in [Some("state"), None, Some("anything else")] {
        let client = probe_asked(&probe.socket, line);
        probe.questions.recv_timeout(WAIT).unwrap().answer(&mut probe.rig.view, vec![(7, 2)], no_picture);
        let answer = client.join().unwrap();
        assert!(answer.ends_with('\n'), "one line: {answer:?}");
        let state: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(state["lines"][0], "hello", "{line:?}");
        assert_eq!(state["textures"], serde_json::json!([[7, 2]]), "the textures are the window's to say");
    }
}

#[test]
fn the_probe_answers_png_with_the_frame_written_as_a_png() {
    let mut probe = probed();
    let file = probe.dir.join("frame.png");
    let size = probe.rig.view.buffer_size();
    let client = probe_asked(&probe.socket, Some(&format!("png {}", file.display())));
    probe.questions.recv_timeout(WAIT).unwrap().answer(&mut probe.rig.view, Vec::new(), |view| {
        let (w, h) = view.buffer_size();
        Ok([10, 20, 30, 255].repeat((w * h) as usize))
    });
    assert_eq!(client.join().unwrap(), "ok\n");
    let mut reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height, info.color_type), (size.0 as u32, size.1 as u32, png::ColorType::Rgba));
    assert_eq!(pixels[..4], [10, 20, 30, 255]);
}

#[test]
fn the_probe_says_why_there_is_no_picture_in_place_of_ok() {
    let mut probe = probed();
    assert_eq!(probe.ask(Some("png /nowhere/at/all.png")), "no frame here\n");
}

#[test]
fn the_probe_sets_the_flow_to_off_or_how_far_along() {
    let mut probe = probed();
    assert_eq!(probe.ask(Some("flow 0.25")), "ok\n");
    assert_eq!(probe.ask(Some("flow off")), "ok\n");
}

#[test]
fn the_probe_refuses_a_flow_that_is_neither() {
    let mut probe = probed();
    assert_eq!(probe.ask(Some("flow far")), "flow takes off or how far along, 0 to 1: far\n");
}

#[test]
fn the_probe_answers_a_refusal_when_there_is_no_window() {
    let probe = probed();
    let client = probe_asked(&probe.socket, None);
    probe.questions.recv_timeout(WAIT).unwrap().refuse("no window");
    assert_eq!(client.join().unwrap(), "no window\n");
}
