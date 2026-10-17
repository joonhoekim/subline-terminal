//! The first screen when there are sessions: a new one, or one to take up again, as rows of
//! cells drawn like any screen. Keys, a click or a tap choose.

use std::time::{SystemTime, UNIX_EPOCH};

use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};
use subline_terminal_proto::{Cell, Color, Cursor, CursorShape, Modes, Screen, SessionInfo, flags};
use unicode_width::UnicodeWidthChar;

/// What a choice asks the window to do.
#[derive(Debug, PartialEq)]
pub enum Choice {
    New(Option<String>),
    Attach(String),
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
}

/// Rows above the list: the heading and a blank.
const TOP: usize = 2;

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
    pub fn set_sessions(&mut self, sessions: Vec<SessionInfo>) {
        self.sessions = sessions;
        self.selected = self.selected.min(self.sessions.len());
        if !std::mem::replace(&mut self.seeded, true) && self.sessions.iter().any(|s| s.ended.is_none() && s.attached == 0) {
            self.selected = 1 + self.sessions.iter().position(|s| s.ended.is_none() && s.attached == 0).unwrap_or(0);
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

    /// The row a point falls on, as a choice.
    pub fn tap(&mut self, row: usize) -> Option<Choice> {
        let i = row.checked_sub(TOP)?;
        if i > self.sessions.len() {
            return None;
        }
        self.selected = i;
        self.chosen(i)
    }

    pub fn key(&mut self, event: &KeyEvent) -> Option<Choice> {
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
        match event.keysym {
            Keysym::Up | Keysym::k => self.selected = self.selected.saturating_sub(1),
            Keysym::Down | Keysym::j => self.selected = (self.selected + 1).min(last),
            Keysym::Return | Keysym::KP_Enter => return self.chosen(self.selected),
            Keysym::n => self.editing = Some((Editing::New, String::new())),
            Keysym::r if self.selected > 0 => {
                let name = self.sessions[self.selected - 1].name.clone();
                self.editing = Some((Editing::Rename(name.clone()), name));
            }
            Keysym::x | Keysym::Delete if self.selected > 0 => return Some(Choice::Kill(self.sessions[self.selected - 1].name.clone())),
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
        let mut line = |r: usize, text: &str, fg: Color, bg: Color, f: u16| {
            if r < rows {
                let row = &mut cells[r * cols..(r + 1) * cols];
                if bg != Color::Background {
                    row.iter_mut().for_each(|c| c.bg = bg);
                }
                put(row, 1, text, fg, bg, f);
            }
        };
        line(0, "터미널 세션", Color::Indexed(12), Color::Background, flags::BOLD);
        let name_w = self.sessions.iter().map(|s| s.name.chars().map(|c| c.width().unwrap_or(0)).sum::<usize>()).max().unwrap_or(0).clamp(8, 24);
        for i in 0..=self.sessions.len() {
            let selected = i == self.selected;
            let text = match i {
                0 => "＋ 새 세션".to_owned(),
                i => {
                    let s = &self.sessions[i - 1];
                    let pad = name_w.saturating_sub(s.name.chars().map(|c| c.width().unwrap_or(0)).sum());
                    format!("{}. {}{}  {:<14} {:<8} {}", i, s.name, " ".repeat(pad), state(s), ago(s.active_ms), s.title)
                }
            };
            let ended = i > 0 && self.sessions[i - 1].ended.is_some();
            let fg = if ended { Color::Indexed(8) } else { Color::Foreground };
            let (fg, bg) = if selected { (Color::Background, Color::Indexed(12)) } else { (fg, Color::Background) };
            line(TOP + i, &format!(" {text}"), fg, bg, 0);
        }
        let help = match &self.editing {
            Some((Editing::New, text)) => format!("새 세션 이름 (비우면 번호): {text}"),
            Some((Editing::Rename(from), text)) => format!("{from}의 새 이름: {text}"),
            None => "↑↓ 고르기 · Enter 붙기 · n 새 세션 · r 이름 바꾸기 · x 끝내기 · Esc 닫기".into(),
        };
        let help_row = (TOP + self.sessions.len() + 2).min(rows - 1);
        line(help_row, &help, if self.editing.is_some() { Color::Foreground } else { Color::Indexed(8) }, Color::Background, 0);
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
        assert_eq!(p.tap(TOP + 3), Some(Choice::Attach("main".into())));
        assert_eq!(p.tap(TOP + 1), None, "ended");
        assert_eq!(p.tap(TOP), Some(Choice::New(None)));
        let text = p.screen(80, 10).text();
        assert!(text[TOP + 3].contains("main") && text[TOP + 3].contains("떨어져 있음"), "{text:?}");
    }
}
