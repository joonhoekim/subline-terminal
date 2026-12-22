//! What ssh asks while a machine is reached (a password, a passphrase, a one-time code, an
//! unknown host key): what it said over the terminal area, the answer typed on the window's
//! line, one question at a time.

use subline_terminal_proto::remote::ask::{Kind, Question, Secret, Talk};

use super::*;

/// The most rows of what ssh said that are shown: a machine may say anything.
pub(super) const MOST_ROWS: usize = 12;

pub(super) struct Asked {
    /// The work whose ssh asks, and the machine it reaches.
    from: ConnId,
    host: String,
    talk: Talk,
    question: Question,
    typed: Secret,
    /// ssh waits for it no more. The question stays until Enter or Esc: whoever was typing the
    /// answer would type the rest of it into the session, or into the next machine's question.
    over: bool,
    /// What is typed may be the rest of a password begun before the question came, so it shows as
    /// dots until it is cleared.
    covered: bool,
}

/// ssh had its answer and is at work: whether it lets the user in or asks again is not known
/// yet. What is typed until then may be a password, so it waits here, in dots, and never goes to
/// the session. The next secret ssh asks for has it.
pub(super) struct Answered {
    from: ConnId,
    host: String,
    talk: Talk,
    typed: Secret,
    /// ssh is through, with something typed that it did not ask for ([`Asked::over`]).
    over: bool,
}

impl Answered {
    /// It has the keys before what another machine's ssh asks: the user is in the middle of it,
    /// or has yet to read that it is over.
    fn begun(&self) -> bool {
        self.over || !self.typed.text().is_empty()
    }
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
pub(super) fn wrapped(text: &str, cols: usize) -> Vec<String> {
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

/// `rows` in no more than `most`. The question itself comes last. The first row stays as well:
/// ssh says there whose words follow (`(me@box) `), which a machine could push out of sight with
/// a long text to have its own words taken for ssh's. So does the `key`'s fingerprint, in the
/// rows from the one with `SHA256:`, as it is what is to be compared before the answer.
pub(super) fn shortened(mut rows: Vec<String>, most: usize, key: bool) -> Vec<String> {
    let over = rows.len().saturating_sub(most);
    if over > 0 && most >= 3 {
        let print = key.then(|| fingerprint(&rows)).flatten().filter(|p| p.len() + 3 <= most);
        let (print, end) = print.map_or((Vec::new(), 1), |p| (rows[p.clone()].to_vec(), p.end));
        let tail = (rows.len() - (most - 2 - print.len())).max(end);
        rows.splice(1..tail, std::iter::once("…".to_owned()).chain(print));
    } else {
        rows.drain(..over);
    }
    rows
}

/// The rows a host key's fingerprint is on: `SHA256:` and 43 characters.
fn fingerprint(rows: &[String]) -> Option<std::ops::Range<usize>> {
    let first = rows.iter().position(|r| r.contains("SHA256:"))?;
    let mut left = "SHA256:".len() + 43;
    let mut end = first;
    while left > 0 && end < rows.len() {
        let row = &rows[end];
        let from = if end == first { row.find("SHA256:").unwrap_or(0) } else { 0 };
        left = left.saturating_sub(row.len() - from);
        end += 1;
    }
    Some(first..end)
}

impl View {
    /// ssh, reaching a machine for the work `conn`, asked something, or waits no more for what
    /// it asked: false when the work is none that asks.
    pub(super) fn ssh_asks(&mut self, conn: ConnId) -> bool {
        let reaching = self.reaching.as_ref().filter(|(work, _)| work.id == conn).map(|(work, host)| (work.talk.clone(), host.clone()));
        let Some((talk, host)) = reaching.or_else(|| self.try_talk(conn).zip(self.machine.clone())) else { return false };
        self.questions_of(conn, &host, &talk);
        self.let_go_of(|a| a.question.gone());
        self.changed();
        true
    }

    /// What the ssh of `conn`, reaching `host`, asks through `talk`.
    pub(super) fn questions_of(&mut self, conn: ConnId, host: &str, talk: &Talk) {
        while let Some(question) = talk.take() {
            let secret = question.kind == Kind::Secret;
            let held = self.answered.extract_if(.., |a| a.from == conn).last();
            let (after, begun) = (held.is_some(), held.as_ref().is_some_and(Answered::begun));
            let shown = (self.asking.is_empty() || begun) && !self.answered.last().is_some_and(Answered::begun);
            // An answer that shows as it is typed gets nothing that may be a password.
            let covered = !secret && (begun || (shown && after && !self.ime.preedit.is_empty()));
            let typed = held.map(|a| a.typed).filter(|_| secret).unwrap_or_default();
            let asked = Asked { from: conn, host: host.to_owned(), talk: talk.clone(), question, typed, over: false, covered };
            // One whose answer is begun comes before those of other machines.
            if begun {
                self.asking.push_front(asked);
            } else {
                self.asking.push_back(asked);
            }
            if shown && !(secret && after) {
                self.drop_composing();
                self.pointer.menu = None;
            }
        }
    }

    /// What is being composed is dropped: it was for what is gone now.
    fn drop_composing(&mut self) {
        self.ime.preedit.clear();
        self.shared.out.push(Effect::DiscardComposing);
    }

    /// The question that is shown and has the keys: the first, unless the user is in the middle
    /// of what comes after an answer to another machine's.
    fn question(&self) -> Option<&Asked> {
        self.asking.front().filter(|_| !self.answered.last().is_some_and(Answered::begun))
    }

    fn question_mut(&mut self) -> Option<&mut Asked> {
        self.asking.front_mut().filter(|_| !self.answered.last().is_some_and(Answered::begun))
    }

    /// What is typed now may be a password, and shows as dots.
    pub(super) fn asked_secret(&self) -> bool {
        match self.question() {
            Some(asked) => asked.question.kind == Kind::Secret,
            None => !self.answered.is_empty(),
        }
    }

    /// The questions `which` are over: the one shown stays, saying so, and the rest go.
    fn let_go_of(&mut self, which: impl Fn(&Asked) -> bool) {
        let mut shown = self.question().is_some();
        self.asking.retain_mut(|a| {
            let first = std::mem::take(&mut shown);
            if a.over || !which(a) {
                return true;
            }
            a.typed.clear();
            a.over = true;
            // Nothing is typed as an answer to a notice.
            first && a.question.kind != Kind::Notice
        });
    }

    /// The work `conn` is over, and what its ssh asked with it.
    pub(super) fn asked_no_more(&mut self, conn: ConnId) {
        self.let_go_of(|a| a.from == conn);
        let composing = self.question().is_none() && !self.ime.preedit.is_empty() && self.answered.last().is_some_and(|a| a.from == conn);
        self.answered.retain_mut(|a| {
            if a.from == conn {
                a.over |= composing || !a.typed.text().is_empty();
                a.typed.clear();
            }
            a.from != conn || a.over
        });
        if composing {
            self.drop_composing();
        }
    }

    /// As [`Self::asked_no_more`] when the user gave the work up, who is not typing an answer.
    pub(super) fn asked_given_up(&mut self, conn: ConnId) {
        self.asking.retain(|a| a.from != conn);
        self.answered.retain(|a| a.from != conn);
    }

    pub(super) fn asked(&self) -> bool {
        !self.asking.is_empty() || !self.answered.is_empty()
    }

    /// Keys go to what ssh asks and are no answer to anything.
    pub(super) fn asked_takes_nothing(&self) -> bool {
        match self.question() {
            Some(asked) => asked.over || asked.question.kind == Kind::Notice,
            None => self.answered.last().is_some_and(|a| a.over),
        }
    }

    /// A key while ssh asks: none goes anywhere else.
    pub(super) fn asked_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        if let Some(action @ (Action::Paste | Action::CloseWindow | Action::FontBigger | Action::FontSmaller | Action::FontReset)) = action {
            self.perform(action);
            return;
        }
        let ctrl = self.modifiers.ctrl;
        let text = keys::search_text(event, &self.modifiers).filter(|_| !ctrl && !self.modifiers.alt && !self.modifiers.logo);
        let Some(asked) = self.question_mut() else { return self.answered_key(event, text) };
        if asked.over {
            if matches!(event.keysym, Keysym::Escape | Keysym::Return | Keysym::KP_Enter) {
                self.asking.pop_front();
                self.changed();
            }
            return;
        }
        match event.keysym {
            Keysym::Escape => return self.give_up_asked(),
            Keysym::Return | Keysym::KP_Enter if asked.answered() => {
                if let Some(Asked { from, host, talk, question, typed, .. }) = self.asking.pop_front() {
                    // ssh takes `yes ` for neither yes nor no.
                    let secret = question.kind == Kind::Secret;
                    question.answer(if secret { typed.text() } else { typed.text().trim() });
                    self.answered.push(Answered { from, host, talk, typed: Secret::default(), over: false });
                }
            }
            Keysym::Return | Keysym::KP_Enter => asked.typed.clear(),
            Keysym::BackSpace => asked.typed.pop(),
            Keysym::u | Keysym::U if ctrl => asked.typed.clear(),
            _ => {
                if let Some(text) = text {
                    asked.typed.push(text);
                    return self.changed();
                }
                return;
            }
        }
        if let Some(asked) = self.question_mut() {
            asked.covered &= !asked.typed.text().is_empty();
        }
        self.changed();
    }

    /// A key, `text` when it types any, while ssh is at work on an answer. Enter sends nothing,
    /// as nothing is asked.
    fn answered_key(&mut self, event: &Key, text: Option<&str>) {
        let Some(answered) = self.answered.last_mut() else { return };
        match event.keysym {
            Keysym::Escape | Keysym::Return | Keysym::KP_Enter if answered.over => drop(self.answered.pop()),
            _ if answered.over => return,
            Keysym::Escape => {
                let (from, talk) = (answered.from, answered.talk.clone());
                return self.give_up_reaching(from, &talk);
            }
            Keysym::Return | Keysym::KP_Enter => return,
            Keysym::BackSpace => answered.typed.pop(),
            Keysym::u | Keysym::U if self.modifiers.ctrl => answered.typed.clear(),
            _ => answered.typed.push(text.unwrap_or_default()),
        }
        self.changed();
    }

    /// Text an input method made, or pasted.
    pub(super) fn asked_text(&mut self, text: &str) {
        match self.question_mut() {
            Some(asked) if !asked.over => asked.typed.push(text),
            Some(_) => {}
            None => {
                if let Some(answered) = self.answered.last_mut().filter(|a| !a.over) {
                    answered.typed.push(text);
                }
            }
        }
    }

    /// No answer: the machine is not reached now.
    fn give_up_asked(&mut self) {
        if let Some(asked) = self.asking.pop_front() {
            self.give_up_reaching(asked.from, &asked.talk);
        }
    }

    /// The machine the work `conn` reaches, whose ssh asks through `talk`, is given up.
    fn give_up_reaching(&mut self, conn: ConnId, talk: &Talk) {
        talk.cancel();
        self.asked_given_up(conn);
        if self.reaching.take_if(|(work, _)| work.id == conn).is_some() {
            self.shared.told = None;
            if let Some(dialog) = &mut self.palette {
                dialog.reach = None;
            }
        }
        self.try_given_up(conn);
        self.changed();
    }

    /// What the window's line says while ssh asks: whose question it is, what is typed, and the
    /// words before where typing goes.
    pub(super) fn asked_line(&self) -> (String, String, Option<String>) {
        let t = lang::t();
        let dots = |typed: &Secret| "•".repeat(typed.text().chars().count() + self.ime.preedit.chars().count());
        let Some(asked) = self.question() else {
            let Some(Answered { host, typed, over, .. }) = self.answered.last() else { return Default::default() };
            if *over {
                return ((t.ask_over)(host), lang::hints(&[(Some("Esc"), t.close)]), None);
            }
            let caret = format!("{} › {}", (t.reaching)(host), dots(typed));
            return (format!("{caret}▏"), lang::hints(&[(Some("Esc"), t.cancel)]), Some(caret));
        };
        let host = &asked.host;
        if asked.over {
            return ((t.ask_over)(host), lang::hints(&[(Some("Esc"), t.close)]), None);
        }
        let said = match asked.question.kind {
            Kind::Notice => return ((t.ask_elsewhere)(host), lang::hints(&[(Some("Esc"), t.cancel)]), None),
            Kind::Secret => dots(&asked.typed),
            _ if asked.covered => dots(&asked.typed),
            _ => format!("{}{}", asked.typed.text(), self.ime.preedit),
        };
        let keys = if asked.question.kind == Kind::Secret { t.send_answer } else { t.ask_yes };
        let caret = format!("{host} › {said}");
        (format!("{caret}▏"), lang::hints(&[(Some("⏎"), keys), (Some("Esc"), t.cancel)]), Some(caret))
    }

    /// What ssh said, over the terminal area above the window's line.
    pub(super) fn asked_rows(&self) -> Vec<Label> {
        let Some(asked) = self.question() else { return Vec::new() };
        let t = lang::t();
        let line = self.window_line_rect();
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let h = (ch * 1.3).round();
        let fit = (((line.y - self.area().y - self.pad()) / h).floor().max(1.0) as usize).min(MOST_ROWS);
        let cols = ((line.w / cw) as usize).saturating_sub(2).max(1);
        let title = if asked.question.again { (t.ask_again)(&asked.host) } else { (t.ask_title)(&asked.host) };
        let said = shortened(wrapped(&asked.question.said, cols), fit.saturating_sub(1).max(1), asked.question.kind == Kind::HostKey);
        let room = fit - said.len();
        let titles = wrapped(&title, cols).into_iter().take(room);
        let rows: Vec<(String, bool)> = titles.map(|r| (r, true)).chain(said.into_iter().map(|r| (r, false))).collect();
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
    use super::{shortened, wrapped};

    #[test]
    fn a_long_text_keeps_whose_it_is_and_the_question_itself() {
        let rows = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>();
        assert_eq!(shortened(rows(9), 4, false), ["0", "…", "7", "8"]);
        assert_eq!(shortened(rows(4), 4, true), rows(4));
        assert_eq!(shortened(rows(5), 2, true), ["3", "4"], "too few rows for both");
    }

    #[test]
    fn a_host_keys_fingerprint_is_kept_whole_when_the_rest_is_cut() {
        let print = format!("SHA256:{}", "x".repeat(43));
        let said = format!(
            "The authenticity of host 'box (10.0.0.1)' can't be established.\nED25519 key fingerprint is: {print}\nThis key is not known by any other names.\nAre you sure you want to continue connecting (yes/no/[fingerprint])?"
        );
        for (cols, most) in [(52, 5), (30, 6), (80, 4)] {
            let rows = shortened(wrapped(&said, cols), most, true);
            assert!(rows.len() <= most, "{rows:?}");
            assert!(rows.concat().contains(&print), "{cols}: {rows:?}");
            assert!(rows[0].starts_with("The authenticity") && rows.last().unwrap().ends_with("[fingerprint])?"), "{rows:?}");
        }
        let few = shortened(wrapped(&said, 30), 4, true);
        assert_eq!((few.len(), few[1].as_str()), (4, "…"), "no part of it, which would look like the whole");
    }

    #[test]
    fn what_ssh_says_is_broken_between_words_and_a_long_word_anywhere() {
        assert_eq!(wrapped("one two three\n\nfour", 8), ["one two ", "three", "four"]);
        assert_eq!(wrapped("SHA256:abcdef", 6), ["SHA256", ":abcde", "f"]);
        assert_eq!(wrapped("비밀번호: ", 6), ["비밀번", "호: "]);
    }
}
