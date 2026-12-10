//! The window's state for tests, on the socket `$SUBLINE_TERMINAL_PROBE` names. Each connection
//! is answered with one line and closed: the view's state as JSON, or, to a connection that
//! first writes `png PATH`, `ok` once the frame is drawn off screen into that file (no screen
//! recording needed). One that writes `flow FRACTION` holds the time of the marks that pass
//! between panes, each drawn that far along its way, for a picture of them on their way; `flow
//! off` lets it go on. A connection that writes nothing is answered with the state once a tenth
//! of a second passed, so one that wants it soon writes a line, `state`.
//!
//! Input goes past the window system, straight to the view, and is answered `ok`: `key COMBO`
//! presses and lets go a key written as `[keys]` writes it (`ctrl+shift+d`, `enter`); `type
//! TEXT`, TEXT a JSON string, types each character as a key; `pointer move|press|release X Y
//! [left|middle|right] [MODIFIERS]` moves the pointer to a point of the window, logical pixels,
//! or presses or lets go a button there (the left one unless named), with modifiers such as `cmd`
//! or `ctrl+shift` held. A window without the keyboard takes them alike: a test needs no
//! permission to post events and takes nothing from the windows in front.

use std::{
    ffi::OsStr,
    io::{self, BufRead, BufReader, Write},
    path::Path,
    sync::mpsc,
    time::Duration,
};

use subline_terminal_proto as proto;

use crate::{
    bindings::Combo,
    keys::{Key, Keysym, Modifiers},
    mouse::Button,
    view::{Pointer, View},
};

const ENV: &str = "SUBLINE_TERMINAL_PROBE";

/// How long a connection's line is waited for.
const LINE: Duration = Duration::from_millis(100);

/// The window is one a test looks at: it stays behind the others and leaves the keyboard alone.
pub fn probed() -> bool {
    std::env::var_os(ENV).is_some()
}

/// What a connection's line asks for.
#[derive(Debug, PartialEq)]
enum Ask {
    State,
    Png(String),
    /// The marks' time held with each that far along, or let go on.
    Flow(Option<f32>),
    /// A key pressed and let go with the modifiers it names.
    Key(Combo),
    /// Each character typed as a key.
    Type(String),
    /// The pointer moved to a point of the window, or a button pressed (true) or let go there,
    /// with modifiers held.
    Pointer {
        at: (f64, f64),
        button: Option<(Button, bool)>,
        modifiers: Modifiers,
    },
    /// A line that asks for nothing there is, and why.
    Unknown(String),
}

impl Ask {
    fn read(line: &str) -> Self {
        let line = line.trim();
        match line.split_once(' ') {
            Some(("png", path)) => Self::Png(path.to_owned()),
            Some(("flow", "off")) => Self::Flow(None),
            Some(("flow", far)) => match far.parse::<f32>() {
                Ok(far) if (0.0..=1.0).contains(&far) => Self::Flow(Some(far)),
                _ => Self::Unknown(format!("flow takes off or how far along, 0 to 1: {far}")),
            },
            Some(("key", combo)) => Combo::parse(combo).map_or_else(Self::Unknown, Self::Key),
            Some(("type", text)) => serde_json::from_str(text).map_or_else(|e| Self::Unknown(format!("type takes a JSON string: {e}")), Self::Type),
            Some(("pointer", words)) => Self::pointer(words).unwrap_or_else(Self::Unknown),
            _ => Self::State,
        }
    }

    /// `move|press|release X Y [BUTTON] [MODIFIERS]`.
    fn pointer(words: &str) -> Result<Self, String> {
        let usage = || format!("pointer takes move, press or release, X and Y, then a button and modifiers: {words}");
        let mut each = words.split_whitespace();
        let kind = each.next();
        let mut number = || each.next().and_then(|v| v.parse::<f64>().ok()).ok_or_else(usage);
        let at = (number()?, number()?);
        let mut button = Button::Left;
        let mut modifiers = Modifiers::default();
        for word in each {
            match word {
                "left" => button = Button::Left,
                "middle" => button = Button::Middle,
                "right" => button = Button::Right,
                held => {
                    let combo = Combo::parse(&format!("{held}+a")).map_err(|_| usage())?;
                    modifiers = Modifiers { ctrl: combo.ctrl, shift: combo.shift, alt: combo.alt, logo: combo.logo, ..modifiers };
                }
            }
        }
        let button = match kind {
            Some("move") => None,
            Some("press") => Some((button, true)),
            Some("release") => Some((button, false)),
            _ => return Err(usage()),
        };
        Ok(Self::Pointer { at, button, modifiers })
    }
}

/// The key a combination presses, as a window gives it to the view: the character Shift makes of
/// it on a US keyboard, and the control character Ctrl makes of that.
fn key_of(combo: &Combo) -> (Key, Modifiers) {
    let modifiers = Modifiers { ctrl: combo.ctrl, shift: combo.shift, alt: combo.alt, logo: combo.logo, ..Default::default() };
    let Some(plain) = combo.key.key_char().filter(|c| !c.is_control()) else {
        return (Key { keysym: combo.key, utf8: None }, modifiers);
    };
    let c = combo.shifted().unwrap_or(if combo.shift { plain.to_ascii_uppercase() } else { plain });
    let utf8 = match c.to_ascii_uppercase() {
        u @ '@'..='_' if combo.ctrl => ((u as u8) & 0x1f) as char,
        _ => c,
    };
    (Key { keysym: Keysym::from_char(c), utf8: Some(utf8.to_string()) }, modifiers)
}

/// A character typed as its key: a line's end is Enter.
fn typed(c: char) -> Key {
    match c {
        '\n' | '\r' => Key { keysym: Keysym::Return, utf8: Some("\r".to_owned()) },
        '\t' => Key { keysym: Keysym::Tab, utf8: Some("\t".to_owned()) },
        c => Key { keysym: Keysym::from_char(c), utf8: Some(c.to_string()) },
    }
}

/// A connection's question, to be answered where the view is.
pub struct Asked {
    ask: Ask,
    answer: mpsc::Sender<String>,
}

/// Listens when the environment asks for it, on a thread of its own. Each question goes to
/// `deliver`, called on that thread, which takes it to where the view is (`Asked::answer`); the
/// next connection waits until it is answered or dropped.
pub fn serve(deliver: impl Fn(Asked) + Send + 'static) {
    if let Some(path) = std::env::var_os(ENV) {
        serve_at(&path, deliver);
    }
}

pub(crate) fn serve_at(path: &OsStr, deliver: impl Fn(Asked) + Send + 'static) {
    let _ = std::fs::remove_file(path);
    let Ok(listener) = proto::Listener::bind(path) else {
        eprintln!("subline-terminal: cannot listen on {}", path.to_string_lossy());
        return;
    };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(LINE));
            let mut line = String::new();
            if let Ok(reading) = stream.try_clone() {
                let _ = BufReader::new(reading).read_line(&mut line);
            }
            let (answer, answered) = mpsc::channel();
            deliver(Asked { ask: Ask::read(&line), answer });
            if let Ok(mut line) = answered.recv() {
                line.push('\n');
                let _ = stream.write_all(line.as_bytes());
            }
        }
    });
}

impl Asked {
    /// Answers from the window's view: its state, with the pictures the renderer holds as
    /// textures (id and version), or the frame as a PNG, or `ok` once the marks' time is held or
    /// let go. `pixels` draws the frame off screen and gives its RGBA rows, `View::buffer_size`
    /// of them; a window that cannot says why.
    pub fn answer(self, view: &mut View, textures: Vec<(u32, u32)>, pixels: impl FnOnce(&mut View) -> Result<Vec<u8>, String>) {
        let line = match &self.ask {
            Ask::Png(path) => {
                let size = view.buffer_size();
                match pixels(view).and_then(|rgba| write_png(Path::new(path), size, &rgba).map_err(|e| e.to_string())) {
                    Ok(()) => "ok".to_owned(),
                    Err(err) => err,
                }
            }
            Ask::Flow(far) => {
                view.hold_flows(*far);
                "ok".to_owned()
            }
            Ask::Key(combo) => {
                let (key, modifiers) = key_of(combo);
                view.key(&key, modifiers);
                view.key_release(&key, modifiers);
                "ok".to_owned()
            }
            Ask::Type(text) => {
                for key in text.chars().map(typed) {
                    view.key(&key, Modifiers::default());
                    view.key_release(&key, Modifiers::default());
                }
                "ok".to_owned()
            }
            Ask::Pointer { at, button, modifiers } => {
                let kind = match *button {
                    None => Pointer::Motion,
                    Some((b, true)) => Pointer::Press(Some(b)),
                    Some((b, false)) => Pointer::Release(Some(b)),
                };
                view.pointer(*at, kind, *modifiers);
                "ok".to_owned()
            }
            Ask::Unknown(why) => why.clone(),
            Ask::State => {
                let mut state = view.probe_state();
                state.textures = textures;
                serde_json::to_string(&state).unwrap_or_default()
            }
        };
        self.say(line);
    }

    /// Answers that there is no view to ask, and why.
    pub fn refuse(self, why: &str) {
        self.say(why.to_owned());
    }

    fn say(self, line: String) {
        let _ = self.answer.send(line);
    }
}

fn write_png(path: &Path, size: (i32, i32), rgba: &[u8]) -> io::Result<()> {
    let mut png = png::Encoder::new(io::BufWriter::new(std::fs::File::create(path)?), size.0 as u32, size.1 as u32);
    png.set_color(png::ColorType::Rgba);
    png.write_header()?.write_image_data(rgba)?;
    Ok(())
}

#[cfg(test)]
#[test]
fn a_line_asks_for_the_state_a_picture_or_the_marks_time_held() {
    assert_eq!(Ask::read("state\n"), Ask::State);
    assert_eq!(Ask::read(""), Ask::State);
    assert_eq!(Ask::read("png /tmp/a b.png\n"), Ask::Png("/tmp/a b.png".into()));
    assert_eq!(Ask::read("flow 0.5\n"), Ask::Flow(Some(0.5)));
    assert_eq!(Ask::read("flow off\n"), Ask::Flow(None));
    assert!(matches!(Ask::read("flow 2\n"), Ask::Unknown(why) if why.contains("0 to 1")));
}

#[cfg(test)]
#[test]
fn a_line_puts_in_a_key_text_or_the_pointer() {
    let key = |line: &str| match Ask::read(line) {
        Ask::Key(combo) => key_of(&combo),
        other => panic!("{other:?}"),
    };
    let (d, m) = key("key ctrl+shift+d\n");
    assert_eq!((d, m.ctrl, m.shift), (Key { keysym: Keysym::D, utf8: Some("\u{4}".into()) }, true, true));
    assert_eq!(key("key shift+/").0, Key { keysym: Keysym::question, utf8: Some("?".into()) });
    assert_eq!(key("key enter").0, Key { keysym: Keysym::Return, utf8: None });
    assert_eq!(key("key cmd+,").1, Modifiers { logo: true, ..Default::default() });
    assert!(matches!(Ask::read("key ctrl+nothing"), Ask::Unknown(_)));
    assert_eq!(Ask::read("type \"echo hi\\n\"\n"), Ask::Type("echo hi\n".into()));
    assert!(matches!(Ask::read("type echo"), Ask::Unknown(_)));
    assert_eq!(typed('\n'), Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    let cmd = Modifiers { logo: true, ..Default::default() };
    assert_eq!(Ask::read("pointer press 10 20.5 cmd"), Ask::Pointer { at: (10.0, 20.5), button: Some((Button::Left, true)), modifiers: cmd });
    let right = Ask::read("pointer release 1 2 right");
    assert_eq!(right, Ask::Pointer { at: (1.0, 2.0), button: Some((Button::Right, false)), modifiers: Modifiers::default() });
    assert_eq!(Ask::read("pointer move 3 4"), Ask::Pointer { at: (3.0, 4.0), button: None, modifiers: Modifiers::default() });
    assert!(matches!(Ask::read("pointer jump 1 2"), Ask::Unknown(_)));
    assert!(matches!(Ask::read("pointer move 1"), Ask::Unknown(_)));
}
