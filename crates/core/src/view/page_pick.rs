//! What the user picked on a page: its way into the session the page was opened from, and the
//! words the viewer shows over the page while the user picks. The viewer knows the page, the
//! view knows whether the program there takes a paste that runs nothing.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::*;

/// The pane and the session a page was opened from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageOrigin {
    pane: PaneId,
    name: String,
    id: Option<SessionId>,
}

/// What the viewer says over a page.
pub struct PageText<'a> {
    /// In the viewer's bar. Typed text (`typed`) shows its end when it does not fit.
    pub words: &'a str,
    pub typed: bool,
    /// The words of the button right of them.
    pub button: Option<&'a str>,
    /// Over the page: under the bar, or at its foot when what they are about is above.
    pub low: bool,
    pub lines: &'a [String],
}

const TEXT: Rgb = [0.9, 0.94, 1.0];
const GROUND: Rgb = [0.11, 0.13, 0.17];
const BUTTON: Rgb = [0.16, 0.36, 0.62];

impl View {
    /// Where a page opened now is opened from: the focused pane.
    pub fn page_origin(&self) -> PageOrigin {
        PageOrigin { pane: self.panes.focus, name: self.pane().name.clone(), id: self.shown_info().map(|s| s.id) }
    }

    /// Whether the program there now hands a paste on to another one, whose own modes do not
    /// show here.
    pub fn hands_on(&self, origin: &PageOrigin) -> bool {
        if !self.panes.all.contains_key(&origin.pane) {
            return false;
        }
        let program = self.info_of(origin.pane).and_then(|s| s.program.as_deref()).and_then(|p| p.rsplit('/').next());
        self.slc_pane(origin.pane) || matches!(program, Some("tmux" | "screen" | "zellij" | "dtach" | "abduco"))
    }

    /// Pastes what the user picked into the session its page was opened from, always inside
    /// brackets and without Enter. Where that cannot be, nothing is sent, and why is returned.
    pub fn paste_picked(&mut self, origin: &PageOrigin, text: &str) -> Result<(), &'static str> {
        let t = lang::t();
        let id = origin.pane;
        let Some(pane) = self.panes.all.get(&id).filter(|p| !p.gone && p.ended.is_none() && !p.name.is_empty()) else { return Err(t.pick_gone) };
        let same = match (origin.id, self.info_of(id)) {
            (Some(id), Some(now)) => now.id == id,
            _ => pane.name == origin.name,
        };
        if !same || self.machine.is_some() || self.conns.reconnecting.is_some() {
            return Err(t.pick_gone);
        }
        if !pane.bracketed() {
            return Err(t.pick_unbracketed);
        }
        if !self.pastes_to_session(id) || pane.pending_paste.is_some() || self.viewer.is_some() || self.sidebar.browse.is_some() {
            return Err(t.pick_busy);
        }
        self.typed_to(id, keys::bracketed(&keys::pasted(text)));
        Ok(())
    }

    /// What was picked goes on the clipboard: the user asked for it, or it could not be pasted.
    pub fn copy_picked(&mut self, text: String) {
        self.shared.set_clipboard(text);
    }

    /// The viewer drew its page, or there is none: what it says comes with [`View::page_text`].
    pub fn page_drawn(&mut self, loaded: bool) {
        self.page_says = loaded.then(String::new);
    }

    /// The viewer's words as a frame to draw over the page. `area` is the viewer's x, y, width
    /// and height, `bar` its bar's height with what it keeps for its buttons at the right, and
    /// `foot` what it keeps below the page, all logical pixels. `scroll` is the first row shown of
    /// the lines, kept in their range.
    pub fn page_text(
        &mut self,
        atlas: &mut scene::Atlas,
        texture: &mut dyn scene::Texture,
        (area, bar, right, foot): ([f64; 4], f64, f64, f64),
        text: &PageText,
        scroll: &mut usize,
    ) -> scene::Frame {
        self.page_says = Some(text.words.to_owned());
        let size = self.buffer_size();
        let labels = self.page_labels(area, (bar, right, foot), text, scroll);
        scene::build(
            atlas,
            texture,
            &mut self.shared.fonts,
            &self.shared.palette,
            &scene::Content { size, panes: vec![], chrome: &[], labels: &labels, side: None, panel: None },
        )
    }

    fn page_labels(&self, area: [f64; 4], (bar, right, foot): (f64, f64, f64), text: &PageText, scroll: &mut usize) -> Vec<Label> {
        let s = self.shared.scale as f32;
        let [x, y, w, h] = area.map(|v| v as f32 * s);
        let [bar, right, foot] = [bar, right, foot].map(|v| v as f32 * s);
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let pad = 8.0 * s;
        let mono = Lettering::Inline { size: self.shared.fonts.size, mono: true, gap: 0.0, underline: None };
        let line = |text: String, rect: Rect| Label { lettering: mono, text, rect, bg: GROUND, fg: TEXT, bold: false, alpha: 0.0 };
        let mut labels = vec![];

        let mut end = x + w - right;
        if let Some(words) = text.button {
            let width = (words.width() as f32 + 2.0) * cw;
            end -= width;
            let rect = Rect::new(end, y + bar * 0.14, width, bar * 0.72);
            labels.push(Label::patch(rect, BUTTON, 1.0));
            labels.push(line(words.to_owned(), Rect { x: rect.x + cw, w: rect.w - cw, ..rect }));
            end -= pad;
        }
        let room = (((end - x - pad) / cw).floor()).max(0.0) as usize;
        let words = if text.typed { tail(text.words, room) } else { head(text.words, room) };
        // Between two lines of inline letters a patch starts the next one anew.
        labels.push(Label::patch(Rect::new(x, y, 0.0, 0.0), GROUND, 0.0));
        labels.push(line(words, Rect::new(x + pad, y, (end - x - pad).max(0.0), bar)));

        let space = (h - bar - foot).max(0.0);
        let cols = (((w - 2.0 * pad) / cw).floor()).max(1.0) as usize;
        let rows: Vec<String> = text.lines.iter().flat_map(|l| wrapped(l, cols.saturating_sub(2).max(1))).collect();
        let shown = rows.len().min(((space - pad) / ch).floor().max(0.0) as usize);
        *scroll = (*scroll).min(rows.len() - shown);
        if shown == 0 {
            return labels;
        }
        let tall = shown as f32 * ch + pad;
        // At the foot only where a useful part of the page stays above it.
        let low = text.low && space - tall >= 4.0 * ch;
        let top = y + bar + if low { space - tall } else { 0.0 };
        labels.push(Label::patch(Rect::new(x, top, w, tall), GROUND, 0.97));
        for (i, row) in rows[*scroll..*scroll + shown].iter().enumerate() {
            let at = Rect::new(x + pad, top + pad / 2.0 + i as f32 * ch, cols as f32 * cw, ch);
            labels.push(Label::patch(at, GROUND, 0.0));
            labels.push(line(row.clone(), at));
            let more = if i == 0 && *scroll > 0 {
                "↑"
            } else if i + 1 == shown && *scroll + shown < rows.len() {
                "↓"
            } else {
                continue;
            };
            let at = Rect { x: at.x + (cols - 1) as f32 * cw, w: cw, ..at };
            labels.push(Label::patch(at, GROUND, 0.0));
            labels.push(line(more.to_owned(), at));
        }
        labels
    }

    /// Whether a page's text can be read in `space` logical pixels between the bar and the foot.
    pub fn page_text_fits(&self, space: f64) -> bool {
        space * self.shared.scale >= 3.0 * f64::from(self.shared.fonts.cell_height) + 8.0 * self.shared.scale
    }

    /// How wide the button with `words` is in the viewer's bar, logical pixels.
    pub fn page_button_width(&self, words: &str) -> f64 {
        (words.width() as f32 + 2.0) as f64 * self.shared.fonts.cell_width as f64 / self.shared.scale
    }
}

/// The start of `text` in `room` cells, or its end for text being typed.
fn head(text: &str, room: usize) -> String {
    if text.width() <= room { text.to_owned() } else { cut(text.chars(), room.saturating_sub(1)) + if room > 0 { "…" } else { "" } }
}

fn tail(text: &str, room: usize) -> String {
    if text.width() <= room {
        return text.to_owned();
    }
    let end: String = cut(text.chars().rev(), room.saturating_sub(1)).chars().rev().collect();
    if room > 0 { format!("…{end}") } else { end }
}

fn cut(chars: impl Iterator<Item = char>, room: usize) -> String {
    let mut width = 0;
    chars
        .take_while(|c| {
            width += c.width().unwrap_or(0);
            width <= room
        })
        .collect()
}

/// `line` in rows of `cols` cells, those after the first a little in.
fn wrapped(line: &str, cols: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut width = 0;
    for c in line.chars() {
        let w = c.width().unwrap_or(0);
        if width + w > cols && width > 2 {
            rows.push("  ".to_owned());
            width = 2;
        }
        width += w;
        rows.last_mut().unwrap().push(c);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_too_long_for_the_bar_shows_its_start_or_its_typed_end() {
        assert_eq!((head("abcdef", 4), tail("abcdef", 4)), ("abc…".into(), "…def".into()));
        assert_eq!((head("가나다", 4), tail("가나다", 4)), ("가…".into(), "…다".into()));
        assert_eq!((head("abc", 0), tail("abc", 0)), (String::new(), String::new()));
    }

    #[test]
    fn a_long_line_goes_on_in_rows_that_fit_wide_characters_too() {
        assert_eq!(wrapped("abcdef", 4), ["abcd", "  ef"]);
        assert_eq!(wrapped("가나다", 5), ["가나", "  다"]);
        assert_eq!(wrapped("", 5), [""]);
        assert!(wrapped("가나", 1).len() <= 2, "ends however narrow");
    }
}
