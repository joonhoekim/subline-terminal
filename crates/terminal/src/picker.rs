//! The sessions to choose from, as rows of cells drawn like any screen: the first screen when
//! there are sessions, and over the session shown (Ctrl+Shift+L), which stays attached until
//! another is chosen. Keys, a click or a tap choose; each row's buttons open it in a new window,
//! rename it or end it (asked twice).

use std::time::{SystemTime, UNIX_EPOCH};

use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};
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

#[derive(Debug, Clone, PartialEq)]
enum Editing {
    New,
    Rename(String),
}

#[derive(Default)]
pub struct Picker {
    pub sessions: Vec<SessionInfo>,
    /// 0 is "new session", then the sessions.
    selected: usize,
    editing: Option<(Editing, String)>,
    seeded: bool,
    /// The session this window shows, when the list is over it.
    pub current: Option<String>,
    /// The row whose end is asked for once and waits for the second ask.
    confirm: Option<usize>,
}

/// Rows above the list: the heading and a blank.
const TOP: usize = 2;
/// Rows each choice takes, a blank between them for fingers.
const GAP: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Button {
    Open,
    Rename,
    End,
}

/// The buttons at a session row's end, from the right: (first column, last column, button).
fn buttons(cols: usize, confirming: bool, ended: bool) -> Vec<(usize, usize, Button)> {
    let all = [(Button::Open, "[새 창]"), (Button::Rename, "[이름]"), (Button::End, if confirming { "[정말 끝내기]" } else { "[끝내기]" })];
    let mut out = Vec::new();
    let mut end = cols.saturating_sub(1);
    for (b, label) in all.iter().rev().filter(|(b, _)| !ended || *b == Button::End) {
        let w: usize = label.chars().map(|c| c.width().unwrap_or(0)).sum();
        let start = end.saturating_sub(w);
        out.push((start, end - 1, *b));
        end = start.saturating_sub(1);
    }
    out
}

fn label(b: Button, confirming: bool) -> &'static str {
    match b {
        Button::Open => "[새 창]",
        Button::Rename => "[이름]",
        Button::End if confirming => "[정말 끝내기]",
        Button::End => "[끝내기]",
    }
}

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

fn state(s: &SessionInfo) -> String {
    match (s.ended, s.attached) {
        (Some(Some(code)), _) => format!("끝남 ({code})"),
        (Some(None), _) => "끝남".into(),
        (None, 0) => "떨어져 있음".into(),
        (None, _) => "다른 창에 붙어 있음".into(),
    }
}

/// Cells for `text` from column `col`, in the colours given; wide characters take two.
fn put(row: &mut [Cell], mut col: usize, text: &str, fg: Color, bg: Color, flags: u16) {
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if w == 0 || col + w > row.len() {
            continue;
        }
        row[col] = Cell { c, extra: None, fg, bg, flags: flags | if w == 2 { flags::WIDE } else { 0 }, underline: None, link: None };
        if w == 2 {
            row[col + 1] = Cell { c: ' ', extra: None, fg, bg, flags: flags::WIDE_SPACER, underline: None, link: None };
        }
        col += w;
    }
}

impl Picker {
    /// The list over the session `current` shows, which comes first chosen.
    pub fn over(current: &str) -> Self {
        Self { current: Some(current.to_owned()), ..Self::default() }
    }

    pub fn set_sessions(&mut self, sessions: Vec<SessionInfo>) {
        self.sessions = sessions;
        self.selected = self.selected.min(self.sessions.len());
        if !std::mem::replace(&mut self.seeded, true) {
            let first = match &self.current {
                Some(name) => self.sessions.iter().position(|s| &s.name == name),
                None => self.sessions.iter().position(|s| s.ended.is_none() && s.attached == 0),
            };
            if let Some(i) = first {
                self.selected = 1 + i;
            }
        }
    }

    /// Whether there is anything to choose besides a new session.
    pub fn worth_showing(&self) -> bool {
        !self.sessions.is_empty()
    }

    fn chosen(&self, i: usize) -> Option<Choice> {
        match i {
            0 => Some(Choice::New(None)),
            i => self.sessions.get(i - 1).filter(|s| s.ended.is_none()).map(|s| Choice::Attach(s.name.clone())),
        }
    }

    /// A new window for choice `i`, as Shift with Enter or a click asks.
    fn opened(&self, i: usize) -> Option<Choice> {
        match self.chosen(i)? {
            Choice::Attach(name) => Some(Choice::Open(name)),
            c => Some(c),
        }
    }

    /// The end of the selected session asked: the second ask ends it.
    fn end(&mut self) -> Option<Choice> {
        let s = self.sessions.get(self.selected.checked_sub(1)?)?;
        if self.confirm == Some(self.selected) {
            self.confirm = None;
            return Some(Choice::Kill(s.name.clone()));
        }
        self.confirm = Some(self.selected);
        None
    }

    fn start_rename(&mut self) {
        if let Some(s) = self.selected.checked_sub(1).and_then(|i| self.sessions.get(i)) {
            let name = s.name.clone();
            self.editing = Some((Editing::Rename(name.clone()), name));
        }
    }

    /// A point on cell (row, col) of a list `cols` wide, with Shift held or not, as a choice.
    pub fn tap(&mut self, row: usize, col: usize, cols: usize, shift: bool) -> Option<Choice> {
        let i = row.checked_sub(TOP).filter(|r| r % GAP == 0)? / GAP;
        if i > self.sessions.len() {
            return None;
        }
        self.selected = i;
        if i > 0 {
            let s = &self.sessions[i - 1];
            let confirming = self.confirm == Some(i);
            if let Some((.., b)) = buttons(cols.max(20), confirming, s.ended.is_some()).into_iter().find(|(a, z, _)| (*a..=*z).contains(&col)) {
                return match b {
                    Button::Open => self.opened(i),
                    Button::Rename => {
                        self.confirm = None;
                        self.start_rename();
                        None
                    }
                    Button::End => self.end(),
                };
            }
        }
        self.confirm = None;
        if shift { self.opened(i) } else { self.chosen(i) }
    }

    pub fn key(&mut self, event: &KeyEvent, shift: bool) -> Option<Choice> {
        if let Some((what, text)) = &mut self.editing {
            match event.keysym {
                Keysym::Return | Keysym::KP_Enter => {
                    let (what, text) = self.editing.take()?;
                    let name = text.trim().to_owned();
                    return match what {
                        Editing::New => Some(Choice::New(Some(name).filter(|n| !n.is_empty()))),
                        Editing::Rename(from) if !name.is_empty() => Some(Choice::Rename { from, to: name }),
                        Editing::Rename(_) => None,
                    };
                }
                Keysym::Escape => self.editing = None,
                Keysym::BackSpace => {
                    text.pop();
                }
                _ => {
                    if let Some(t) = event.utf8.as_deref().filter(|t| t.chars().all(|c| !c.is_control())) {
                        text.push_str(t);
                    }
                    let _ = what;
                }
            }
            return None;
        }
        let last = self.sessions.len();
        if !matches!(event.keysym, Keysym::x | Keysym::Delete) {
            self.confirm = None;
        }
        match event.keysym {
            Keysym::Up | Keysym::k => self.selected = self.selected.saturating_sub(1),
            Keysym::Down | Keysym::j => self.selected = (self.selected + 1).min(last),
            Keysym::Return | Keysym::KP_Enter if shift => return self.opened(self.selected),
            Keysym::Return | Keysym::KP_Enter => return self.chosen(self.selected),
            Keysym::n => self.editing = Some((Editing::New, String::new())),
            Keysym::r => self.start_rename(),
            Keysym::x | Keysym::Delete => return self.end(),
            Keysym::Escape | Keysym::q => return Some(Choice::Close),
            s if (Keysym::_1.raw()..=Keysym::_9.raw()).contains(&s.raw()) => {
                let i = (s.raw() - Keysym::_1.raw() + 1) as usize;
                if i <= last {
                    self.selected = i;
                    return self.chosen(i);
                }
            }
            _ => {}
        }
        None
    }

    /// Starts renaming a session, as `r` on it does.
    pub fn rename(&mut self, name: &str) {
        self.editing = Some((Editing::Rename(name.to_owned()), name.to_owned()));
    }

    /// Typed text while a name is being edited (an input method's commit).
    pub fn typed(&mut self, text: &str) -> bool {
        match &mut self.editing {
            Some((_, name)) => {
                name.push_str(text);
                true
            }
            None => false,
        }
    }

    pub fn screen(&self, cols: u16, rows: u16) -> Screen {
        let (cols, rows) = (cols.max(20) as usize, rows.max(4) as usize);
        let blank = Cell { c: ' ', extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None };
        let mut cells = vec![blank; cols * rows];
        let line = |cells: &mut [Cell], r: usize, text: &str, fg: Color, bg: Color, f: u16| {
            if r < rows {
                let row = &mut cells[r * cols..(r + 1) * cols];
                if bg != Color::Background {
                    row.iter_mut().for_each(|c| c.bg = bg);
                }
                put(row, 1, text, fg, bg, f);
            }
        };
        line(&mut cells, 0, "터미널 세션", Color::Indexed(12), Color::Background, flags::BOLD);
        let name_w = self.sessions.iter().map(|s| s.name.chars().map(|c| c.width().unwrap_or(0)).sum::<usize>()).max().unwrap_or(0).clamp(8, 24);
        for i in 0..=self.sessions.len() {
            let selected = i == self.selected;
            let text = match i {
                0 => "＋ 새 세션".to_owned(),
                i => {
                    let s = &self.sessions[i - 1];
                    let pad = name_w.saturating_sub(s.name.chars().map(|c| c.width().unwrap_or(0)).sum());
                    let state = if self.current.as_ref() == Some(&s.name) { "이 창".to_owned() } else { state(s) };
                    format!("{}. {}{}  {:<14} {:<8} {}", i, s.name, " ".repeat(pad), state, ago(s.active_ms), s.title)
                }
            };
            let ended = i > 0 && self.sessions[i - 1].ended.is_some();
            let fg = if ended { Color::Indexed(8) } else { Color::Foreground };
            let (fg, bg) = if selected { (Color::Background, Color::Indexed(12)) } else { (fg, Color::Background) };
            let r = TOP + GAP * i;
            line(&mut cells, r, &format!(" {text}"), fg, bg, 0);
            if i > 0 && r < rows {
                let confirming = self.confirm == Some(i);
                let row = &mut cells[r * cols..(r + 1) * cols];
                let buttons = buttons(cols, confirming, ended);
                // The row's own text gives way to its buttons.
                if let Some(&(first, ..)) = buttons.last() {
                    row[first.saturating_sub(1)..].iter_mut().for_each(|c| *c = Cell { c: ' ', bg, ..c.clone() });
                }
                for (start, _, b) in buttons {
                    let (fg, bg) = match (b, confirming) {
                        (Button::End, true) => (Color::Background, Color::Indexed(9)),
                        _ if selected => (Color::Background, bg),
                        _ => (Color::Indexed(12), bg),
                    };
                    put(row, start, label(b, confirming), fg, bg, 0);
                }
            }
        }
        let help = match &self.editing {
            Some((Editing::New, text)) => format!("새 세션 이름 (비우면 번호): {text}"),
            Some((Editing::Rename(from), text)) => format!("{from}의 새 이름: {text}"),
            None if self.current.is_some() => "↑↓ 고르기 · Enter 이 창에서 · Shift+Enter 새 창 · n 새 세션 · r 이름 · x 두 번 끝내기 · Esc 돌아가기".into(),
            None => "↑↓ 고르기 · Enter 이 창에서 · Shift+Enter 새 창 · n 새 세션 · r 이름 · x 두 번 끝내기 · Esc 닫기".into(),
        };
        let help_row = (TOP + GAP * self.sessions.len() + 2).min(rows - 1);
        line(&mut cells, help_row, &help, if self.editing.is_some() { Color::Foreground } else { Color::Indexed(8) }, Color::Background, 0);
        let cursor = match &self.editing {
            Some(_) => Cursor {
                col: (1 + help.chars().map(|c| c.width().unwrap_or(0)).sum::<usize>()).min(cols - 1) as u16,
                row: help_row as u16,
                shape: CursorShape::Beam,
                visible: true,
                blinking: false,
            },
            None => Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: false, blinking: false },
        };
        Screen { cols: cols as u16, rows: rows as u16, cells, cursor, modes: Modes::default(), offset: 0, history: 0, above: 0, links: Vec::new(), scrolled: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(name: &str, attached: u32, ended: Option<Option<i32>>) -> SessionInfo {
        SessionInfo { name: name.into(), title: String::new(), attached, ended, active_ms: 0 }
    }

    #[test]
    fn the_first_detached_session_is_chosen_first_and_ended_ones_cannot_be_attached() {
        let mut p = Picker::default();
        p.set_sessions(vec![session("old", 0, Some(Some(0))), session("busy", 1, None), session("main", 0, None)]);
        assert_eq!(p.tap(TOP + 3 * GAP, 4, 80, false), Some(Choice::Attach("main".into())));
        assert_eq!(p.tap(TOP + GAP, 4, 80, false), None, "ended");
        assert_eq!(p.tap(TOP, 4, 80, false), Some(Choice::New(None)));
        assert_eq!(p.tap(TOP + 1, 4, 80, false), None, "the blank between");
        let text = p.screen(80, 12).text();
        assert!(text[TOP + 3 * GAP].contains("main") && text[TOP + 3 * GAP].contains("떨어져 있음"), "{text:?}");
    }

    #[test]
    fn shift_or_the_button_opens_a_new_window_and_ending_is_asked_twice() {
        let mut p = Picker::over("main");
        p.set_sessions(vec![session("main", 1, None), session("other", 0, None)]);
        let text = p.screen(80, 12).text();
        assert!(text[TOP + GAP].contains("이 창") && text[TOP + GAP].ends_with("[새 창] [이름] [끝내기]"), "{text:?}");
        assert_eq!(p.tap(TOP + 2 * GAP, 4, 80, true), Some(Choice::Open("other".into())));
        let open = text[TOP + GAP].chars().count() - "[새 창] [이름] [끝내기]".chars().count();
        let col = |t: &str| text[TOP + GAP][..text[TOP + GAP].find(t).unwrap()].chars().map(|c| c.width().unwrap_or(0)).sum::<usize>() + 1;
        assert_eq!(p.tap(TOP + GAP, col("[새 창]"), 80, false), Some(Choice::Open("main".into())), "{open}");
        let end = col("[끝내기]");
        assert_eq!(p.tap(TOP + 2 * GAP, end, 80, false), None, "asked once");
        assert!(p.screen(80, 12).text()[TOP + 2 * GAP].ends_with("[정말 끝내기]"));
        let end = p.screen(80, 12).text()[TOP + 2 * GAP].find("[정말").map(|i| p.screen(80, 12).text()[TOP + 2 * GAP][..i].chars().map(|c| c.width().unwrap_or(0)).sum::<usize>() + 1).unwrap();
        assert_eq!(p.tap(TOP + 2 * GAP, end, 80, false), Some(Choice::Kill("other".into())));
        assert_eq!(p.tap(TOP + GAP, col("[이름]"), 80, false), None);
        assert!(p.screen(80, 12).text().iter().any(|l| l.contains("main의 새 이름: main")), "renaming");
    }
}
