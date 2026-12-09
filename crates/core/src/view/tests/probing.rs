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
    assert_eq!(layout, serde_json::json!({ "mode": "master-stack", "tree": 0, "borders": [] }));
}

/// One connection to the probe at `path`, which writes `line` when there is one, and the line
/// it is answered with.
fn probe_asked(path: &std::path::Path, line: Option<&str>) -> std::thread::JoinHandle<String> {
    use std::io::{BufRead, BufReader, Write};
    let (path, line) = (path.to_owned(), line.map(str::to_owned));
    std::thread::spawn(move || {
        let mut stream = proto::Stream::connect(&path).expect("the probe listens");
        if let Some(line) = line {
            writeln!(stream, "{line}").unwrap();
        }
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).unwrap();
        answer
    })
}

#[test]
fn the_probe_answers_each_connection_with_a_line_the_state_or_a_png_of_the_frame() {
    use crate::window::probe;
    let dir = subline_terminal_testkit::Scratch::new("probe");
    let socket = dir.join("probe");
    let (asked, questions) = std::sync::mpsc::channel();
    probe::serve_at(socket.as_os_str(), move |question| drop(asked.send(question)));
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["hello"], Modes::default());
    let no_picture = |_: &mut View| Err("no frame here".to_owned());
    let wait = Duration::from_secs(10);

    for line in [Some("state"), None, Some("anything else")] {
        let client = probe_asked(&socket, line);
        questions.recv_timeout(wait).unwrap().answer(&mut rig.view, vec![(7, 2)], no_picture);
        let answer = client.join().unwrap();
        assert!(answer.ends_with('\n'), "one line: {answer:?}");
        let state: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(state["lines"][0], "hello", "{line:?}");
        assert_eq!(state["textures"], serde_json::json!([[7, 2]]), "the textures are the window's to say");
    }

    let file = dir.join("frame.png");
    let size = rig.view.buffer_size();
    let client = probe_asked(&socket, Some(&format!("png {}", file.display())));
    questions.recv_timeout(wait).unwrap().answer(&mut rig.view, Vec::new(), |view| {
        let (w, h) = view.buffer_size();
        Ok([10, 20, 30, 255].repeat((w * h) as usize))
    });
    assert_eq!(client.join().unwrap(), "ok\n");
    let mut reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height, info.color_type), (size.0 as u32, size.1 as u32, png::ColorType::Rgba));
    assert_eq!(pixels[..4], [10, 20, 30, 255]);

    let client = probe_asked(&socket, Some("png /nowhere/at/all.png"));
    questions.recv_timeout(wait).unwrap().answer(&mut rig.view, Vec::new(), no_picture);
    assert_eq!(client.join().unwrap(), "no frame here\n", "why there is no picture, in place of ok");

    for (line, answer) in [("flow 0.25", "ok\n"), ("flow off", "ok\n"), ("flow far", "flow takes off or how far along, 0 to 1: far\n")] {
        let client = probe_asked(&socket, Some(line));
        questions.recv_timeout(wait).unwrap().answer(&mut rig.view, Vec::new(), no_picture);
        assert_eq!(client.join().unwrap(), answer, "{line}");
    }

    let client = probe_asked(&socket, None);
    questions.recv_timeout(wait).unwrap().refuse("no window");
    assert_eq!(client.join().unwrap(), "no window\n");
}
