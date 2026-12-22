//! What ssh asks while a machine is reached (a password, a passphrase, a one-time code, an
//! unknown host key): what it said over the terminal area, the answer typed on the window's
//! line, one question at a time.

use subline_terminal_proto::remote::ask::{Kind, Question, Secret, Talk};

use super::*;

/// The most rows of what ssh said that are shown: a machine may say anything.
const MOST_ROWS: usize = 12;

pub(super) struct Asked {
    /// The work whose ssh asks, and the machine it reaches.
    from: ConnId,
    host: String,
    talk: Talk,
    question: Question,
    typed: Secret,
}

impl Asked {
    /// Whether what is typed is an answer to the question. A key never seen is accepted by the
    /// word ssh itself asks for, or by the fingerprint it said.
    fn answered(&self) -> bool {
        let typed = self.typed.text().trim();
        match self.question.kind {
            Kind::Secret => true,
            Kind::Confirm => typed == "yes",
            Kind::HostKey => {
                typed == "yes" || (typed.starts_with("SHA256:") && self.question.said.split_whitespace().any(|w| w.trim_end_matches('.') == typed))
            }
            Kind::Notice | Kind::ChangedKey => false,
        }
    }
}

/// `text` in rows of `cols` cells, broken between words where it can be.
fn wrapped(text: &str, cols: usize) -> Vec<String> {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    let mut rows = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut row = String::new();
        for word in line.split_inclusive(' ') {
            if !row.is_empty() && row.width() + word.trim_end().width() > cols {
                rows.push(std::mem::take(&mut row));
            }
            for c in word.chars() {
                if !row.is_empty() && row.width() + c.width().unwrap_or(0) > cols && c != ' ' {
                    rows.push(std::mem::take(&mut row));
                }
                row.push(c);
            }
        }
        rows.push(row);
    }
    rows
}

impl View {
    /// ssh, reaching a machine for the work `conn`, asked something, or waits no more for what
    /// it asked: false when the work is none that asks.
    pub(super) fn ssh_asks(&mut self, conn: ConnId) -> bool {
        let reaching = self.reaching.as_ref().filter(|(work, _)| work.id == conn).map(|(work, host)| (work.talk.clone(), host.clone()));
        let Some((talk, host)) = reaching.or_else(|| self.try_talk(conn).zip(self.machine.clone())) else { return false };
        let before = self.asking.len();
        while let Some(question) = talk.take() {
            self.asking.push_back(Asked { from: conn, host: host.clone(), talk: talk.clone(), question, typed: Secret::default() });
        }
        if before == 0 && !self.asking.is_empty() {
            self.ime.preedit.clear();
            self.shared.out.push(Effect::DiscardComposing);
            self.pointer.menu = None;
        }
        self.asking.retain(|a| !a.question.gone());
        self.changed();
        true
    }

    /// The work `conn` is over, and what its ssh asked with it.
    pub(super) fn asked_no_more(&mut self, conn: ConnId) {
        self.asking.retain(|a| a.from != conn);
    }

    pub(super) fn asked(&self) -> bool {
        !self.asking.is_empty()
    }

    /// A key while ssh asks: none goes anywhere else.
    pub(super) fn asked_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        if let Some(action @ (Action::Paste | Action::CloseWindow | Action::FontBigger | Action::FontSmaller | Action::FontReset)) = action {
            self.perform(action);
            return;
        }
        let Some(asked) = self.asking.front_mut() else { return };
        let ctrl = self.modifiers.ctrl;
        match event.keysym {
            Keysym::Escape => return self.give_up_asked(),
            Keysym::Return | Keysym::KP_Enter if asked.answered() => {
                if let Some(Asked { question, typed, .. }) = self.asking.pop_front() {
                    question.answer(typed.text().trim_end_matches(['\r', '\n']));
                }
            }
            Keysym::Return | Keysym::KP_Enter => asked.typed.clear(),
            Keysym::BackSpace => asked.typed.pop(),
            Keysym::u | Keysym::U if ctrl => asked.typed.clear(),
            _ => {
                if let Some(text) = keys::search_text(event, &self.modifiers).filter(|_| !ctrl && !self.modifiers.alt && !self.modifiers.logo) {
                    asked.typed.push(text);
                }
            }
        }
        self.changed();
    }

    /// Text an input method made, or pasted.
    pub(super) fn asked_text(&mut self, text: &str) {
        if let Some(asked) = self.asking.front_mut() {
            asked.typed.push(text);
        }
    }

    /// No answer: the machine is not reached now.
    fn give_up_asked(&mut self) {
        let Some(asked) = self.asking.pop_front() else { return };
        asked.talk.cancel();
        self.asked_no_more(asked.from);
        if self.reaching.take_if(|(work, _)| work.id == asked.from).is_some() {
            self.shared.told = None;
            if let Some(dialog) = &mut self.palette {
                dialog.reach = None;
            }
        }
        self.try_given_up(asked.from);
        self.changed();
    }

    /// What the window's line says while ssh asks: whose question it is, what is typed, and the
    /// words before where typing goes.
    pub(super) fn asked_line(&self) -> (String, String, Option<String>) {
        let t = lang::t();
        let Some(asked) = self.asking.front() else { return Default::default() };
        let host = &asked.host;
        let said = match asked.question.kind {
            Kind::Notice => return ((t.ask_elsewhere)(host), lang::hints(&[(Some("Esc"), t.cancel)]), None),
            Kind::Secret => {
                let composing = self.ime.preedit.chars().count();
                "•".repeat(asked.typed.text().chars().count() + composing)
            }
            _ => format!("{}{}", asked.typed.text(), self.ime.preedit),
        };
        let keys = if asked.question.kind == Kind::Secret { t.send_answer } else { t.ask_yes };
        let caret = format!("{host} › {said}");
        (format!("{caret}▏"), lang::hints(&[(Some("⏎"), keys), (Some("Esc"), t.cancel)]), Some(caret))
    }

    /// What ssh said, over the terminal area above the window's line.
    pub(super) fn asked_rows(&self) -> Vec<Label> {
        let Some(asked) = self.asking.front() else { return Vec::new() };
        let t = lang::t();
        let line = self.window_line_rect();
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let h = (ch * 1.3).round();
        let fit = (((line.y - self.area().y - self.pad()) / h).floor().max(1.0) as usize).min(MOST_ROWS);
        let cols = ((line.w / cw) as usize).saturating_sub(2).max(1);
        let title = if asked.question.again { (t.ask_again)(&asked.host) } else { (t.ask_title)(&asked.host) };
        let mut said = wrapped(&asked.question.said, cols);
        // The question itself comes last.
        said.drain(..said.len().saturating_sub(fit.saturating_sub(1).max(1)));
        let titles = if fit > said.len() { wrapped(&title, cols) } else { Vec::new() };
        let room = fit - said.len();
        let rows: Vec<(String, bool)> = titles.into_iter().take(room).map(|r| (r, true)).chain(said.into_iter().map(|r| (r, false))).collect();
        let p = &self.shared.palette;
        let (n, bg) = (rows.len(), p.mix(0.16));
        rows.into_iter()
            .enumerate()
            .map(|(i, (text, title))| {
                let rect = Rect::new(line.x, line.y - h * (n - i) as f32, line.w, h);
                let fg = if title && asked.question.again { p.rgb(proto::Color::Indexed(1)) } else { p.foreground };
                Label { lettering: Lettering::Cell, text, rect, bg, fg, bold: title, alpha: 0.98 }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::wrapped;

    #[test]
    fn what_ssh_says_is_broken_between_words_and_a_long_word_anywhere() {
        assert_eq!(wrapped("one two three\n\nfour", 8), ["one two ", "three", "four"]);
        assert_eq!(wrapped("SHA256:abcdef", 6), ["SHA256", ":abcde", "f"]);
        assert_eq!(wrapped("비밀번호: ", 6), ["비밀번", "호: "]);
    }
}
