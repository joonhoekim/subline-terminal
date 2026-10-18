//! The window's state for tests, on the socket `$SUBLINE_TERMINAL_PROBE` names: each connection
//! is answered with one JSON line and closed.

use std::{
    io::Write,
    os::unix::net::{UnixListener, UnixStream},
};

use serde::Serialize;
use smithay_client_toolkit::reexports::calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic};

use super::App;

pub const ENV: &str = "SUBLINE_TERMINAL_PROBE";

#[derive(Serialize)]
pub struct State {
    pub name: String,
    pub title: String,
    /// The picker's rows while it is up.
    pub picker: Option<Vec<String>>,
    /// The rows drawn, trailing blanks cut.
    pub lines: Vec<String>,
    pub cols: u16,
    pub rows: u16,
    pub offset: usize,
    /// The offset of the screen the daemon last sent.
    pub shown_offset: usize,
    pub history: usize,
    pub scroll_px: f64,
    /// Long lines shown whole, how far along the view is (buffer pixels), and the screen's width
    /// in cells.
    pub unwrap: bool,
    pub along_px: f64,
    pub screen_cols: u16,
    pub scrolling: bool,
    pub alt_screen: bool,
    pub bracketed_paste: bool,
    pub zoom: f32,
    pub pan: (f32, f32),
    pub sharp: bool,
    /// "New output" shown, x, y, width, height in logical pixels.
    pub badge: Option<(f32, f32, f32, f32)>,
    /// The title bar's close button, when the window draws a bar.
    pub close: Option<(f32, f32, f32, f32)>,
    pub selection: Option<String>,
    /// The menu's items and where each is, logical pixels.
    pub menu: Option<Vec<(String, (f32, f32, f32, f32))>>,
    /// The scrollbar while it shows: the thumb's top and height, logical pixels, and its ticks.
    pub scrollbar: Option<(f32, f32, usize)>,
    /// The bar along the bottom while it shows: the thumb's left and width, and the track's top,
    /// logical pixels.
    pub along_bar: Option<(f32, f32, f32)>,
    /// The find bar: what is looked for, how many were found, which is shown.
    pub find: Option<(String, usize, usize)>,
    pub copied: Option<String>,
    /// What this window made the primary selection.
    pub primary: Option<String>,
    pub font_size: f32,
    pub background: String,
    /// A cell, the padding round the grid and where the first cell is, logical pixels.
    pub cell: (f32, f32),
    pub pad: f32,
    pub origin: (f32, f32),
    pub frames: u64,
    /// The program asked for a blinking cursor, and whether it shows now.
    pub blinking: bool,
    pub cursor_on: bool,
    /// Where the pointer was last seen on the window, logical pixels.
    pub pointer: (f64, f64),
    pub focused: bool,
    /// Logical size and output scale.
    pub size: (u32, u32),
    pub scale: f64,
    /// The buffer drawn, pixels.
    pub buffer: (i32, i32),
}

impl App {
    pub fn probe_state(&self) -> State {
        let grid = self.grid();
        let screen = self.screen.as_ref();
        State {
            name: self.name.clone(),
            title: self.window_title.clone(),
            picker: self.picker.as_ref().map(|p| p.screen(grid.cols, grid.rows).text()),
            lines: screen.map(|s| s.text()).unwrap_or_default(),
            cols: grid.cols,
            rows: grid.rows,
            offset: self.offset,
            shown_offset: screen.map_or(0, |s| s.offset),
            history: screen.map_or(0, |s| s.history),
            scroll_px: self.scroller.px,
            unwrap: self.unwrap,
            along_px: self.hscroll.px,
            screen_cols: screen.map_or(0, |s| s.cols),
            scrolling: self.scroller.is_moving()
                || self.hscroll.is_moving()
                || self.panner.iter().any(crate::scroll::Scroller::is_moving)
                || self.finger.is_some(),
            alt_screen: screen.is_some_and(|s| s.modes.alt_screen),
            bracketed_paste: screen.is_some_and(|s| s.modes.bracketed_paste),
            zoom: self.zoom,
            pan: self.pan,
            sharp: self.sharp,
            badge: self.badge().map(|b| logical(b.rect, self.scale)),
            close: self.bar().map(|(_, c)| logical(c.rect, self.scale)),
            scrollbar: self.scrollbar().map(|bar| {
                let (top, height) = bar.thumb(self.lines_up());
                let s = self.scale as f32;
                (top / s, height / s, self.prompt_lines.len() + self.find.as_ref().map_or(0, |f| f.matches.len()))
            }),
            along_bar: self.along_bar().map(|bar| {
                let (left, width) = bar.thumb(self.hscroll.px);
                let s = self.scale as f32;
                (left / s, width / s, bar.track.1 / s)
            }),
            find: self.find.as_ref().map(|f| (f.query.clone(), f.matches.len(), f.current)),
            menu: self.menu.as_ref().map(|m| m.items.iter().map(|(item, rect)| (item.words().to_owned(), logical(*rect, self.scale))).collect()),
            selection: self.selection.zip(screen).map(|(sel, s)| sel.text(s)),
            copied: self.copied.as_ref().map(|(_, text)| text.clone()),
            primary: self.primary_text.as_ref().map(|(_, text)| text.clone()),
            font_size: self.font_size,
            background: self.palette.background.iter().map(|v| format!("{:02x}", (v * 255.0).round() as u8)).collect(),
            cell: (self.fonts.cell_width / self.scale as f32, self.fonts.cell_height / self.scale as f32),
            pad: self.config.padding,
            origin: {
                let l = self.layout();
                (l.origin.0 / self.scale as f32, l.origin.1 / self.scale as f32)
            },
            frames: self.frames,
            blinking: screen.is_some_and(|s| s.cursor.blinking),
            cursor_on: self.blink_on,
            pointer: self.pointer_at,
            focused: self.focused,
            size: self.size,
            scale: self.scale,
            buffer: self.buffer_size(),
        }
    }
}

fn logical((x, y, w, h): (f32, f32, f32, f32), scale: f64) -> (f32, f32, f32, f32) {
    let s = scale as f32;
    (x / s, y / s, w / s, h / s)
}

/// Listens when the environment asks for it.
pub fn listen(handle: &LoopHandle<'static, App>) {
    let Some(path) = std::env::var_os(ENV) else { return };
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        eprintln!("subline-terminal: cannot listen on {}", path.to_string_lossy());
        return;
    };
    let _ = listener.set_nonblocking(true);
    let _ = handle.insert_source(Generic::new(listener, Interest::READ, Mode::Level), |_, listener, app: &mut App| {
        while let Ok((stream, _)) = listener.accept() {
            answer(stream, app);
        }
        Ok(PostAction::Continue)
    });
}

fn answer(mut stream: UnixStream, app: &App) {
    let _ = stream.set_nonblocking(false);
    if let Ok(mut line) = serde_json::to_string(&app.probe_state()) {
        line.push('\n');
        let _ = stream.write_all(line.as_bytes());
    }
}
