//! The sessions to choose from, drawn in cells as a framed list in the manner of Zellij's
//! session manager: a search line, the sessions (two rows each, for fingers), the chosen one's
//! details with buttons, and the keys as ribbons along the bottom. It is the first screen when
//! there are sessions, and comes over the session shown (Ctrl+Shift+L), which stays attached
//! until another is chosen.
//!
//! Typing searches; the actions are Ctrl's (^N new, ^R rename, ^X twice ends). A tap chooses a
//! row and a tap on the chosen one takes it up; the buttons and ribbons can be tapped.

use std::time::{SystemTime, UNIX_EPOCH};

use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym, Modifiers};
use subline_terminal_proto::{Cell, Color, Cursor, CursorShape, Modes, Screen, SessionInfo, flags};
use unicode_width::UnicodeWidthChar;

/// What a choice asks the window to do.
#[derive(Debug, PartialEq)]
pub enum Choice {
    New(Option<String>),
    /// This window shows it.
    Attach(String),
    /// A new window shows it.
    Open(String),
    Kill(String),
    Rename { from: String, to: String },
    Close,
}

#[derive(Default)]
pub struct Picker {
    pub sessions: Vec<SessionInfo>,
    /// The session this window shows, when the list is over it.
    pub current: Option<String>,
    query: String,
    /// Into the items shown (the sessions found, then a new one).
    selected: usize,
    /// A session being renamed, and the name typed so far.
    renaming: Option<(String, String)>,
    /// The session whose end was asked once.
    confirm: Option<String>,
    seeded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Item {
    Session(usize),
    New,
}

/// What a press on a cell does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Item(usize),
    Here,
    Open,
    Rename,
    End,
    New,
    Back,
}

const ACCENT: Color = Color::Indexed(12);
const DIM: Color = Color::Indexed(8);
const SURFACE: Color = Color::Indexed(0);
const GREEN: Color = Color::Indexed(10);
const YELLOW: Color = Color::Indexed(11);
const RED: Color = Color::Indexed(9);
/// Powerline's right-pointing solid triangle, drawn by the terminal itself.
const ARROW: char = '\u{e0b0}';

fn ago(ms: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let s = now.saturating_sub(ms) / 1000;
    match s {
        0..60 => "방금".into(),
        60..3600 => format!("{}분 전", s / 60),
        3600..86400 => format!("{}시간 전", s / 3600),
        _ => format!("{}일 전", s / 86400),
    }
}

fn width(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// `text` cut to `w` cells, with an ellipsis when it was longer.
fn fit(text: &str, w: usize) -> String {
    if width(text) <= w {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        if width(&out) + c.width().unwrap_or(0) + 1 > w {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// Cells being drawn, and what pressing each does.
struct Canvas {
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
    hits: Vec<(usize, usize, usize, Hit)>,
}

impl Canvas {
    fn blank() -> Cell {
        Cell { c: ' ', extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None }
    }

    /// `text` from (row, col) on, kept before `end`; the column after it.
    fn put(&mut self, row: usize, mut col: usize, end: usize, text: &str, fg: Color, bg: Color, f: u16) -> usize {
        if row >= self.rows {
            return col;
        }
        let end = end.min(self.cols);
        for c in text.chars() {
            let w = c.width().unwrap_or(0);
            if w == 0 || col + w > end {
                continue;
            }
            let at = row * self.cols + col;
            self.cells[at] = Cell { c, extra: None, fg, bg, flags: f | if w == 2 { flags::WIDE } else { 0 }, underline: None, link: None };
            if w == 2 {
                self.cells[at + 1] = Cell { c: ' ', extra: None, fg, bg, flags: flags::WIDE_SPACER, underline: None, link: None };
            }
            col += w;
        }
        col
    }

    fn fill(&mut self, row: usize, from: usize, to: usize, bg: Color) {
        if row < self.rows {
            for c in &mut self.cells[row * self.cols + from.min(self.cols)..row * self.cols + to.min(self.cols)] {
                *c = Cell { bg, ..Self::blank() };
            }
        }
    }

    fn hit(&mut self, row: usize, from: usize, to: usize, what: Hit) {
        self.hits.push((row, from, to, what));
    }

    /// A button as a ribbon: the key on the accent, the words after, an arrow into the
    /// background; the column after it.
    fn ribbon(&mut self, row: usize, col: usize, end: usize, key: &str, words: &str, colour: Color, what: Option<Hit>) -> usize {
        let start = col;
        let col = self.put(row, col, end, &format!(" {key} "), Color::Background, colour, flags::BOLD);
        let col = self.put(row, col, end, &format!(" {words} "), Color::Foreground, SURFACE, 0);
        let col = self.put(row, col, end, &ARROW.to_string(), SURFACE, Color::Background, 0);
        if let Some(what) = what {
            self.hit(row, start, col, what);
        }
        col
    }
}

impl Picker {
    /// The list over the session `current` shows, which comes first chosen.
    pub fn over(current: &str) -> Self {
        Self { current: Some(current.to_owned()), ..Self::default() }
    }

    pub fn set_sessions(&mut self, sessions: Vec<SessionInfo>) {
        let chosen = self.chosen_name();
        self.sessions = sessions;
        let items = self.items();
        let first = match (chosen, std::mem::replace(&mut self.seeded, true)) {
            (Some(name), true) => Some(name),
            _ => self.current.clone().or_else(|| self.sessions.iter().find(|s| s.ended.is_none() && s.attached == 0).map(|s| s.name.clone())),
        };
        self.selected = first.and_then(|name| items.iter().position(|i| matches!(i, Item::Session(s) if self.sessions[*s].name == name))).unwrap_or(0).min(items.len() - 1);
    }

    /// Whether there is anything to choose besides a new session.
    pub fn worth_showing(&self) -> bool {
        !self.sessions.is_empty()
    }

    /// The sessions the search finds, then a new one.
    fn items(&self) -> Vec<Item> {
        let q = self.query.to_lowercase();
        let found = self.sessions.iter().enumerate().filter(|(_, s)| q.is_empty() || s.name.to_lowercase().contains(&q) || s.title.to_lowercase().contains(&q));
        found.map(|(i, _)| Item::Session(i)).chain([Item::New]).collect()
    }

    fn chosen_item(&self) -> Item {
        let items = self.items();
        items[self.selected.min(items.len() - 1)]
    }

    fn chosen_session(&self) -> Option<&SessionInfo> {
        match self.chosen_item() {
            Item::Session(i) => self.sessions.get(i),
            Item::New => None,
        }
    }

    fn chosen_name(&self) -> Option<String> {
        self.chosen_session().map(|s| s.name.clone())
    }

    fn new_session(&self) -> Choice {
        Choice::New(Some(self.query.trim().to_owned()).filter(|n| !n.is_empty()))
    }

    /// The chosen item taken up: here, or in a new window.
    fn take(&mut self, new_window: bool) -> Option<Choice> {
        self.confirm = None;
        match self.chosen_item() {
            Item::New => Some(self.new_session()),
            Item::Session(i) => {
                let s = &self.sessions[i];
                if s.ended.is_some() {
                    return None;
                }
                Some(if new_window { Choice::Open(s.name.clone()) } else { Choice::Attach(s.name.clone()) })
            }
        }
    }

    /// The end of the chosen session asked: the second ask ends it.
    fn end(&mut self) -> Option<Choice> {
        let name = self.chosen_name()?;
        if self.confirm.as_ref() == Some(&name) {
            self.confirm = None;
            return Some(Choice::Kill(name));
        }
        self.confirm = Some(name);
        None
    }

    fn start_rename(&mut self) {
        if let Some(name) = self.chosen_name() {
            self.renaming = Some((name.clone(), name));
        }
    }

    /// Starts renaming a session, as ^R on it does.
    pub fn rename(&mut self, name: &str) {
        if let Some(i) = self.items().iter().position(|i| matches!(i, Item::Session(s) if self.sessions[*s].name == name)) {
            self.selected = i;
        }
        self.renaming = Some((name.to_owned(), name.to_owned()));
    }

    fn search(&mut self, text: &str) {
        self.query.push_str(text);
        self.selected = 0;
        self.confirm = None;
    }

    fn act(&mut self, what: Hit, shift: bool) -> Option<Choice> {
        match what {
            Hit::Item(i) if i == self.selected => self.take(shift),
            Hit::Item(i) => {
                self.selected = i;
                self.confirm = None;
                None
            }
            Hit::Here => self.take(false),
            Hit::Open => self.take(true),
            Hit::Rename => {
                self.start_rename();
                None
            }
            Hit::End => self.end(),
            Hit::New => Some(self.new_session()),
            Hit::Back => Some(Choice::Close),
        }
    }

    /// A press on cell (row, col) of a list of `cols` × `rows`, with Shift held or not.
    pub fn tap(&mut self, row: usize, col: usize, cols: u16, rows: u16, shift: bool) -> Option<Choice> {
        let canvas = self.draw(cols, rows);
        let what = canvas.hits.iter().rev().find(|(r, a, z, _)| *r == row && (*a..*z).contains(&col)).map(|h| h.3)?;
        self.act(what, shift)
    }

    pub fn key(&mut self, event: &KeyEvent, m: &Modifiers) -> Option<Choice> {
        if let Some((from, text)) = &mut self.renaming {
            match event.keysym {
                Keysym::Return | Keysym::KP_Enter => {
                    let (from, to) = (from.clone(), text.trim().to_owned());
                    self.renaming = None;
                    return (!to.is_empty() && to != from).then_some(Choice::Rename { from, to });
                }
                Keysym::Escape => self.renaming = None,
                Keysym::BackSpace => {
                    text.pop();
                }
                _ => {
                    if let Some(t) = event.utf8.as_deref().filter(|t| !m.ctrl && t.chars().all(|c| !c.is_control())) {
                        text.push_str(t);
                    }
                }
            }
            return None;
        }
        let last = self.items().len() - 1;
        let sym = event.keysym;
        if !(m.ctrl && matches!(sym, Keysym::x | Keysym::X)) && sym != Keysym::Delete {
            self.confirm = None;
        }
        match sym {
            Keysym::Up => self.selected = self.selected.saturating_sub(1),
            Keysym::Down => self.selected = (self.selected + 1).min(last),
            Keysym::Page_Up => self.selected = self.selected.saturating_sub(5),
            Keysym::Page_Down => self.selected = (self.selected + 5).min(last),
            Keysym::Home if self.query.is_empty() => self.selected = 0,
            Keysym::End if self.query.is_empty() => self.selected = last,
            Keysym::Return | Keysym::KP_Enter => return self.take(m.shift),
            Keysym::Escape if !self.query.is_empty() => {
                self.query.clear();
                self.selected = 0;
            }
            Keysym::Escape => return Some(Choice::Close),
            Keysym::BackSpace => {
                self.query.pop();
                self.selected = 0;
            }
            Keysym::Delete => return self.end(),
            Keysym::n | Keysym::N if m.ctrl => return Some(self.new_session()),
            Keysym::r | Keysym::R if m.ctrl => self.start_rename(),
            Keysym::x | Keysym::X if m.ctrl => return self.end(),
            _ => {
                if let Some(t) = event.utf8.as_deref().filter(|t| !m.ctrl && !m.alt && !t.is_empty() && t.chars().all(|c| !c.is_control())) {
                    self.search(t);
                }
            }
        }
        None
    }

    /// Typed text (an input method's commit): into the name being edited, or the search.
    pub fn typed(&mut self, text: &str) -> bool {
        match &mut self.renaming {
            Some((_, name)) => name.push_str(text),
            None => self.search(text),
        }
        true
    }

    pub fn screen(&self, cols: u16, rows: u16) -> Screen {
        let canvas = self.draw(cols, rows);
        let (cols, rows) = (canvas.cols, canvas.rows);
        let editing = self.renaming.as_ref().map_or(&self.query, |(_, t)| t);
        let label = if self.renaming.is_some() { "새 이름 › " } else { "찾기 › " };
        let cursor = Cursor { col: (2 + width(label) + width(editing)).min(cols - 2) as u16, row: 1, shape: CursorShape::Beam, visible: true, blinking: false };
        Screen { cols: cols as u16, rows: rows as u16, cells: canvas.cells, cursor, modes: Modes::default(), offset: 0, history: 0, above: 0, links: Vec::new(), scrolled: 0 }
    }

    fn draw(&self, cols: u16, rows: u16) -> Canvas {
        let (cols, rows) = (cols.max(24) as usize, rows.max(8) as usize);
        let mut c = Canvas { cols, rows, cells: vec![Canvas::blank(); cols * rows], hits: Vec::new() };
        let items = self.items();
        let selected = self.selected.min(items.len() - 1);
        // The frame: the list on the left, the chosen one's details on the right when it fits.
        let pane = cols >= 72;
        let split = if pane { (cols * 9 / 20).max(30) } else { cols - 1 };
        let bottom = rows - 2;
        let line = |n: usize| "─".repeat(n);
        let title = " 터미널 세션 ";
        let count = format!(" {}개 ", self.sessions.len());
        c.put(0, 0, cols, &format!("╭─{}{}{}─╮", " ".repeat(width(title)), line(cols.saturating_sub(5 + width(title) + width(&count))), " ".repeat(width(&count))), DIM, Color::Background, 0);
        c.put(0, 2, cols, title, ACCENT, Color::Background, flags::BOLD);
        c.put(0, cols - 2 - width(&count), cols, &count, DIM, Color::Background, 0);
        for r in 1..bottom {
            c.put(r, 0, cols, "│", DIM, Color::Background, 0);
            c.put(r, cols - 1, cols, "│", DIM, Color::Background, 0);
        }
        let middle = if pane { format!("├{}┬{}┤", line(split - 1), line(cols - split - 2)) } else { format!("├{}┤", line(cols - 2)) };
        c.put(2, 0, cols, &middle, DIM, Color::Background, 0);
        let foot = if pane { format!("╰{}┴{}╯", line(split - 1), line(cols - split - 2)) } else { format!("╰{}╯", line(cols - 2)) };
        c.put(bottom, 0, cols, &foot, DIM, Color::Background, 0);
        if pane {
            for r in 3..bottom {
                c.put(r, split, cols, "│", DIM, Color::Background, 0);
            }
        }
        // The search line, or the new name being typed.
        match &self.renaming {
            Some((from, text)) => {
                let col = c.put(1, 2, cols - 1, "새 이름 › ", YELLOW, Color::Background, flags::BOLD);
                let col = c.put(1, col, cols - 1, text, Color::Foreground, Color::Background, 0);
                c.put(1, col + 2, cols - 1, &format!("{from}의 새 이름 · Enter 바꾸기 · Esc 그만"), DIM, Color::Background, 0);
            }
            None => {
                let col = c.put(1, 2, cols - 1, "찾기 › ", ACCENT, Color::Background, flags::BOLD);
                let col = c.put(1, col, cols - 1, &self.query, Color::Foreground, Color::Background, 0);
                if self.query.is_empty() {
                    c.put(1, col + 1, cols - 1, "이름이나 제목을 치면 걸러진다", DIM, Color::Background, 0);
                }
            }
        }
        // The list, two rows an item, scrolled to keep the chosen one in sight.
        let (top, left_end) = (3, split);
        let room = (bottom - top) / 2;
        let first = selected.saturating_sub(room.saturating_sub(1));
        for (k, &item) in items.iter().enumerate().skip(first).take(room) {
            let r = top + 2 * (k - first);
            let chosen = k == selected;
            let bg = if chosen { SURFACE } else { Color::Background };
            c.fill(r, 1, left_end, bg);
            c.fill(r + 1, 1, left_end, bg);
            if chosen {
                c.put(r, 1, left_end, "▌", ACCENT, bg, 0);
                c.put(r + 1, 1, left_end, "▌", ACCENT, bg, 0);
            }
            match item {
                Item::Session(i) => {
                    let s = &self.sessions[i];
                    let here = self.current.as_ref() == Some(&s.name);
                    let (dot, colour) = match (s.ended, here, s.attached) {
                        (Some(_), ..) => ("✕", RED),
                        (None, true, _) => ("●", GREEN),
                        (None, false, 0) => ("○", Color::Foreground),
                        (None, false, _) => ("●", YELLOW),
                    };
                    c.put(r, 3, left_end, dot, colour, bg, 0);
                    let when = ago(s.active_ms);
                    let name_end = left_end.saturating_sub(width(&when) + 2);
                    let fg = if s.ended.is_some() { DIM } else { Color::Foreground };
                    c.put(r, 5, name_end, &fit(&s.name, name_end.saturating_sub(6)), if chosen { ACCENT } else { fg }, bg, if chosen { flags::BOLD } else { 0 });
                    c.put(r, left_end - 1 - width(&when), left_end, &when, DIM, bg, 0);
                    let under = match (here, s.title.is_empty()) {
                        (true, true) => "이 창".to_owned(),
                        (true, false) => format!("이 창 · {}", s.title),
                        (false, _) => s.title.clone(),
                    };
                    c.put(r + 1, 5, left_end - 1, &fit(&under, left_end.saturating_sub(7)), DIM, bg, 0);
                }
                Item::New => {
                    let words = if self.query.trim().is_empty() { "새 세션".to_owned() } else { format!("새 세션 \"{}\"", self.query.trim()) };
                    c.put(r, 3, left_end, "＋", ACCENT, bg, 0);
                    c.put(r, 6, left_end - 1, &fit(&words, left_end.saturating_sub(8)), if chosen { ACCENT } else { Color::Foreground }, bg, if chosen { flags::BOLD } else { 0 });
                    c.put(r + 1, 6, left_end - 1, "Enter로 만들기", DIM, bg, 0);
                }
            }
            c.hit(r, 1, left_end, Hit::Item(k));
            c.hit(r + 1, 1, left_end, Hit::Item(k));
        }
        if first > 0 {
            c.put(top - 1, left_end.saturating_sub(4), left_end, " ▲ ", DIM, Color::Background, 0);
        }
        if first + room < items.len() {
            c.put(bottom, left_end.saturating_sub(4), left_end, " ▼ ", DIM, Color::Background, 0);
        }
        // The chosen one's details and buttons.
        if pane {
            let (x, end) = (split + 2, cols - 2);
            let mut r = top;
            match items[selected] {
                Item::Session(i) => {
                    let s = &self.sessions[i];
                    let here = self.current.as_ref() == Some(&s.name);
                    c.put(r, x, end, &fit(&s.name, end - x), ACCENT, Color::Background, flags::BOLD);
                    r += 1;
                    let (state, colour) = match (s.ended, here, s.attached) {
                        (Some(Some(code)), ..) => (format!("끝남 ({code})"), RED),
                        (Some(None), ..) => ("끝남".to_owned(), RED),
                        (None, true, _) => ("이 창에 붙어 있음".to_owned(), GREEN),
                        (None, false, 0) => ("떨어져 있음".to_owned(), Color::Foreground),
                        (None, false, n) => (format!("다른 창 {n}개에 붙어 있음"), YELLOW),
                    };
                    let col = c.put(r, x, end, &state, colour, Color::Background, 0);
                    c.put(r, col, end, &format!(" · {}", ago(s.active_ms)), DIM, Color::Background, 0);
                    r += 1;
                    if !s.title.is_empty() {
                        c.put(r, x, end, &fit(&s.title, end - x), DIM, Color::Background, 0);
                    }
                    r += 2;
                    let confirming = self.confirm.as_ref() == Some(&s.name);
                    let mut buttons = Vec::new();
                    if s.ended.is_none() {
                        buttons.push(("Enter", if here { "이 창에서 계속" } else { "이 창에서 보기" }, ACCENT, Hit::Here));
                        buttons.push(("⇧Enter", "새 창으로", ACCENT, Hit::Open));
                        buttons.push(("^R", "이름 바꾸기", ACCENT, Hit::Rename));
                    }
                    let end_words = match (confirming, s.ended.is_some()) {
                        (true, _) => "정말? 한 번 더",
                        (false, true) => "목록에서 지우기",
                        (false, false) => "끝내기",
                    };
                    buttons.push(("^X", end_words, if confirming { RED } else { ACCENT }, Hit::End));
                    for (key, words, colour, what) in buttons {
                        if r + 1 >= bottom {
                            break;
                        }
                        c.ribbon(r, x, end, key, words, colour, Some(what));
                        r += 2;
                    }
                }
                Item::New => {
                    c.put(r, x, end, "새 세션", ACCENT, Color::Background, flags::BOLD);
                    r += 1;
                    let name = if self.query.trim().is_empty() { "이름: 번호로".to_owned() } else { format!("이름: {}", self.query.trim()) };
                    c.put(r, x, end, &name, DIM, Color::Background, 0);
                    r += 3;
                    c.ribbon(r, x, end, "Enter", "만들기", ACCENT, Some(Hit::New));
                }
            }
        }
        // The keys, as ribbons along the bottom.
        let back = if self.current.is_some() { "돌아가기" } else { "닫기" };
        let mut col = 0;
        for (key, words, what) in [
            ("↑↓", "고르기", None),
            ("Enter", "이 창", Some(Hit::Here)),
            ("⇧Enter", "새 창", Some(Hit::Open)),
            ("^N", "새로", Some(Hit::New)),
            ("^R", "이름", Some(Hit::Rename)),
            ("^X", "끝내기", Some(Hit::End)),
            ("Esc", back, Some(Hit::Back)),
        ] {
            let w = width(key) + width(words) + 5;
            if col + w > cols {
                break;
            }
            col = c.ribbon(rows - 1, col, cols, key, words, DIM, what);
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(name: &str, attached: u32, ended: Option<Option<i32>>) -> SessionInfo {
        SessionInfo { name: name.into(), title: format!("{name}'s title"), attached, ended, active_ms: 0 }
    }

    fn key(p: &mut Picker, sym: Keysym, text: Option<&str>, ctrl: bool, shift: bool) -> Option<Choice> {
        let event = KeyEvent { time: 0, raw_code: 0, keysym: sym, utf8: text.map(str::to_owned) };
        p.key(&event, &Modifiers { ctrl, shift, ..Default::default() })
    }

    fn picker() -> Picker {
        let mut p = Picker::over("main");
        p.set_sessions(vec![session("old", 0, Some(Some(0))), session("main", 1, None), session("build", 0, None)]);
        p
    }

    /// The (row, col) of the first cell of `text` on the drawn list.
    fn find(p: &Picker, text: &str) -> (usize, usize) {
        let s = p.screen(100, 30);
        let lines = s.text();
        let row = lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {lines:#?}"));
        (row, width(&lines[row][..lines[row].find(text).unwrap()]))
    }

    #[test]
    fn the_session_shown_comes_first_chosen_and_typing_searches() {
        let mut p = picker();
        let text = p.screen(100, 30).text().join("\n");
        assert!(text.contains("이 창에 붙어 있음") && text.contains("╭─ 터미널 세션"), "{text}");
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Attach("main".into())));
        key(&mut p, Keysym::b, Some("b"), false, false);
        key(&mut p, Keysym::u, Some("u"), false, false);
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, true), Some(Choice::Open("build".into())), "found, in a new window");
        key(&mut p, Keysym::z, Some("z"), false, false);
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::New(Some("buz".into()))), "nothing found: a new one of that name");
        assert_eq!(key(&mut p, Keysym::Escape, None, false, false), None, "Esc clears the search first");
        assert_eq!(key(&mut p, Keysym::Escape, None, false, false), Some(Choice::Close));
    }

    #[test]
    fn ending_is_asked_twice_and_renaming_edits_the_name() {
        let mut p = picker();
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
        assert!(p.screen(100, 30).text().join("\n").contains("정말? 한 번 더"));
        assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), Some(Choice::Kill("main".into())));
        key(&mut p, Keysym::r, Some("\u{12}"), true, false);
        key(&mut p, Keysym::BackSpace, None, false, false);
        key(&mut p, Keysym::X, Some("X"), false, false);
        assert_eq!(key(&mut p, Keysym::Return, Some("\r"), false, false), Some(Choice::Rename { from: "main".into(), to: "maiX".into() }));
        assert_eq!(key(&mut p, Keysym::n, Some("\u{e}"), true, false), Some(Choice::New(None)));
    }

    #[test]
    fn a_tap_chooses_a_row_a_second_takes_it_up_and_the_buttons_do_what_they_say() {
        let mut p = picker();
        let (row, col) = find(&p, "build");
        assert_eq!(p.tap(row, col, 100, 30, false), None, "chosen");
        assert_eq!(p.tap(row + 1, col, 100, 30, false), Some(Choice::Attach("build".into())), "taken up");
        let (row, col) = find(&p, "새 창으로");
        assert_eq!(p.tap(row, col, 100, 30, false), Some(Choice::Open("build".into())));
        let (row, col) = find(&p, "끝내기 ");
        assert_eq!(p.tap(row, col, 100, 30, false), None);
        let (row, col) = find(&p, "정말?");
        assert_eq!(p.tap(row, col, 100, 30, false), Some(Choice::Kill("build".into())));
        let (row, col) = find(&p, "돌아가기");
        assert_eq!(p.tap(row, col, 100, 30, false), Some(Choice::Close));
        let (row, col) = find(&p, "old");
        p.tap(row, col, 100, 30, false);
        assert_eq!(p.tap(row, col, 100, 30, false), None, "an ended one cannot be taken up");
        assert!(p.screen(100, 30).text().join("\n").contains("목록에서 지우기"));
    }

    #[test]
    fn a_narrow_window_has_no_details_and_long_lists_scroll() {
        let mut p = Picker::default();
        p.set_sessions((0..30).map(|i| session(&format!("s{i}"), 0, None)).collect());
        let narrow = p.screen(50, 12).text().join("\n");
        assert!(!narrow.contains("┬"), "{narrow}");
        for _ in 0..20 {
            key(&mut p, Keysym::Down, None, false, false);
        }
        let text = p.screen(50, 12).text().join("\n");
        assert!(text.contains("s20") && !text.contains("s1 ") && text.contains("▲"), "{text}");
    }
}
