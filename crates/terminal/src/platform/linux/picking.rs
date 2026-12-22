//! Picking an element of the page in the viewer. While the mode is on, the pointer and the keys
//! stay in the window: the page hears only the wheel, so it can neither take a click nor make
//! one. The outline and the words are drawn by the window over the page's picture.

use std::time::Instant;
use subline_terminal::web::grab::{self, Aim, Ask, Picked};
use subline_terminal_core::{
    lang,
    view::{PageOrigin, PageText},
};

use super::{picker::Found, sheet::BAR, *};

/// How long the bar says what became of a pick.
const SAID_FOR: Duration = Duration::from_secs(6);

/// The mode, what it holds, and what is said after it.
pub struct Picking {
    /// Where the page was opened from. None for a page nothing is picked on.
    origin: Option<PageOrigin>,
    step: Step,
    said: Option<(String, Instant)>,
    /// The input method's place before the note took it.
    ime: Option<Option<(i32, i32, i32, i32)>>,
}

enum Step {
    Off,
    /// The pointer's place on the page, CSS pixels, and the element there.
    Aim {
        at: Option<(f64, f64)>,
        aim: Option<Aim>,
        reading: bool,
    },
    Review {
        picked: Box<Picked>,
        note: String,
        preedit: String,
        scroll: usize,
    },
}

impl Picking {
    pub fn new(origin: Option<PageOrigin>) -> Self {
        Self { origin, step: Step::Off, said: None, ime: None }
    }

    pub fn offered(&self) -> bool {
        self.origin.is_some()
    }

    pub fn on(&self) -> bool {
        !matches!(self.step, Step::Off)
    }

    /// The bar's words take the place of its grip and of its other buttons.
    pub fn speaks(&self) -> bool {
        self.on() || self.said.is_some()
    }

    pub fn reviewing(&self) -> bool {
        matches!(self.step, Step::Review { .. })
    }

    /// What of the element shows, CSS pixels of the viewport.
    pub fn outline(&self) -> Option<[f64; 4]> {
        match &self.step {
            Step::Off => None,
            Step::Aim { aim, .. } => aim.as_ref().map(|aim| aim.seen),
            Step::Review { picked, .. } => Some(picked.aim.seen).filter(|[_, _, w, h]| *w > 0. && *h > 0.),
        }
    }

    /// The words over the page, as `draw` puts them there.
    pub fn text<T>(&mut self, page: (u32, u32), draw: impl FnOnce(&PageText, &mut usize) -> T) -> Option<T> {
        let t = lang::t();
        let words = match &mut self.step {
            Step::Review { picked, note, preedit, scroll } => {
                let [_, y, _, h] = picked.aim.seen;
                let low = y + h / 2. < f64::from(page.1) / 2.;
                let words = format!("{}{note}{preedit}▏", t.pick_note);
                return Some(draw(&PageText { words: &words, typed: true, button: Some(t.pick_paste), low, lines: picked.lines() }, scroll));
            }
            Step::Aim { reading: true, .. } => t.pick_reading,
            Step::Aim { aim, .. } => match (&self.said, aim) {
                (Some((said, _)), _) => said,
                (None, Some(aim)) => &aim.label,
                (None, None) => t.pick_aim,
            },
            Step::Off => &self.said.as_ref()?.0,
        };
        Some(draw(&PageText { words, typed: false, button: None, low: false, lines: &[] }, &mut 0))
    }

    fn say(&mut self, words: String) {
        self.said = Some((words, Instant::now()));
    }

    /// Whether what was said has been there long enough, and is gone now.
    pub fn quieted(&mut self) -> bool {
        self.said.take_if(|(_, since)| since.elapsed() > SAID_FOR).is_some()
    }

    /// What the input method composes and commits is the note's. False when the mode is off.
    pub fn compose(&mut self, composing: &str, commit: Option<&str>) -> bool {
        if let Step::Review { note, preedit, .. } = &mut self.step {
            *preedit = grab::clean(composing, 200);
            type_into(note, commit.unwrap_or_default());
        }
        self.on()
    }

    /// Takes the page's answer. One for a click that Esc took back is not the next click's.
    fn answered(&mut self, found: Found) -> Answered {
        let Step::Aim { at, aim, reading } = &mut self.step else { return Answered::Nothing };
        match found {
            Found::Aimed(found) if !*reading => {
                let found = found.filter(|_| at.is_some());
                if *aim == found {
                    return Answered::Nothing;
                }
                *aim = found;
                Answered::Changed
            }
            Found::Missed(point) if *reading && *at == Some(point) => {
                *reading = false;
                self.say(lang::t().pick_missed.to_owned());
                Answered::Changed
            }
            Found::Picked(point, picked) if *reading && *at == Some(point) => {
                self.step = Step::Review { picked, note: String::new(), preedit: String::new(), scroll: 0 };
                Answered::Review
            }
            _ => Answered::Nothing,
        }
    }

    fn scroll_by(&mut self, rows: isize) {
        if let Step::Review { scroll, .. } = &mut self.step {
            *scroll = scroll.saturating_add_signed(rows);
        }
    }
}

#[derive(Debug, PartialEq)]
enum Answered {
    Nothing,
    Changed,
    Review,
}

fn type_into(note: &mut String, text: &str) {
    let room = grab::NOTE.saturating_sub(note.chars().count());
    note.extend(text.chars().filter(|c| !c.is_control()).take(room));
}

impl App {
    /// Turns the mode on, or off when it is on: only the bar's button and the terminal's key
    /// come here.
    pub fn toggle_pick(&mut self) {
        let Some(web) = &mut self.web else { return };
        if web.picking.on() {
            return self.leave_pick();
        }
        // A button held down is the page's until it is let go.
        if !web.picking.offered() || !web.loaded || web.buttons != 0 {
            return;
        }
        if web.in_place() && !web.readable(&self.view) {
            web.toggle_size();
        }
        web.picking.said = None;
        web.picking.step = Step::Aim { at: None, aim: None, reading: false };
        self.draw_web_soon();
    }

    /// Leaves the mode. A pick not pasted goes with its picture.
    pub fn leave_pick(&mut self) {
        self.drop_pick();
        self.draw_web_soon();
    }

    /// [`App::leave_pick`] for a viewer that is about to be folded or closed.
    pub fn drop_pick(&mut self) {
        let Some(web) = &mut self.web else { return };
        if !web.picking.on() {
            return;
        }
        web.picking.step = Step::Off;
        web.browser.ask(Ask::Off);
        if let Some(Some(was)) = web.picking.ime.take() {
            self.ime.set_cursor(was);
        }
        self.ime.discard();
    }

    /// The page's answer.
    pub fn found(&mut self, found: Found) {
        let Some(web) = &mut self.web else { return };
        match web.picking.answered(found) {
            Answered::Nothing => return,
            Answered::Changed => {}
            Answered::Review => {
                web.picking.ime = Some(self.ime.cursor);
                let [x, y, ..] = web.area;
                self.ime.set_cursor((x as i32 + 8, y as i32, 1, BAR as i32));
                self.ime.discard();
            }
        }
        self.draw_web_soon();
    }

    /// The page drew itself anew: what is under a pointer at rest may be another element.
    pub fn aim_again(&self) {
        if let Some(web) = &self.web
            && let Step::Aim { at: Some((x, y)), reading: false, .. } = web.picking.step
        {
            web.browser.ask(Ask::Aim(x, y));
        }
    }

    /// The pointer over the page, at a point in CSS pixels, or off it.
    pub fn pick_pointer(&mut self, point: Option<(f64, f64)>, event: &PointerEventKind) {
        let Some(web) = &mut self.web else { return };
        match (&mut web.picking.step, event) {
            (Step::Aim { at, aim, reading: false }, _) if point.is_none() => {
                *at = None;
                if aim.take().is_some() {
                    self.draw_web_soon();
                }
            }
            (Step::Aim { at, reading: false, .. }, PointerEventKind::Motion { .. } | PointerEventKind::Enter { .. }) => {
                *at = point;
                self.aim_again();
            }
            (Step::Aim { at, reading, .. }, PointerEventKind::Press { button: BTN_LEFT, .. }) if !*reading => {
                *at = point;
                if let Some((x, y)) = point {
                    *reading = true;
                    web.picking.said = None;
                    web.browser.ask(Ask::Pick(x, y));
                    self.draw_web_soon();
                }
            }
            (Step::Review { .. }, PointerEventKind::Axis { vertical, .. }) if vertical.absolute != 0. => {
                web.picking.scroll_by(if vertical.absolute < 0. { -2 } else { 2 });
                self.draw_web_soon();
            }
            _ => {}
        }
    }

    /// A key while the mode is on. All of them stay here. True when its release does too.
    pub fn pick_key(&mut self, event: &KeyEvent, repeat: bool) -> bool {
        let ctrl = self.modifiers.ctrl;
        let Some(web) = &mut self.web else { return false };
        let leaves = event.keysym == Keysym::Escape || ctrl && matches!(event.keysym, Keysym::w | Keysym::W);
        if !repeat && leaves {
            self.leave_pick();
            return true;
        }
        let Step::Review { note, .. } = &mut web.picking.step else { return false };
        match event.keysym {
            Keysym::Return | Keysym::KP_Enter if !repeat => {
                self.paste_pick(false);
                return true;
            }
            Keysym::c | Keysym::C if ctrl && !repeat => {
                self.paste_pick(true);
                return true;
            }
            Keysym::BackSpace => drop(note.pop()),
            Keysym::Up => web.picking.scroll_by(-1),
            Keysym::Down => web.picking.scroll_by(1),
            Keysym::Page_Up => web.picking.scroll_by(-8),
            Keysym::Page_Down => web.picking.scroll_by(8),
            _ if !ctrl && !self.modifiers.alt && !self.modifiers.logo => type_into(note, event.utf8.as_deref().unwrap_or_default()),
            _ => {}
        }
        self.draw_web_soon();
        false
    }

    /// The user confirmed what the panel shows: into the session the page was opened from, or
    /// on the clipboard when asked for or when that session cannot take it. The keys stay with
    /// the page, so that no second Enter sends it. Where the panel has no room to show it, the
    /// page takes the window first, and the next Enter pastes.
    pub fn paste_pick(&mut self, copy: bool) {
        let Some(web) = &mut self.web else { return };
        if !copy && web.in_place() && !web.readable(&self.view) {
            // The page is laid out anew: the element is not where it was.
            if let Step::Review { picked, .. } = &mut web.picking.step {
                picked.aim.seen = [0.; 4];
            }
            web.toggle_size();
            return self.draw_web_soon();
        }
        let Step::Review { picked, note, preedit, .. } = std::mem::replace(&mut web.picking.step, Step::Aim { at: None, aim: None, reading: false }) else {
            return self.leave_pick();
        };
        let Some(origin) = web.picking.origin.clone() else { return };
        let note = note + &preedit;
        let t = lang::t();
        let pasted = if copy { None } else { Some(self.view.paste_picked(&origin, &picked.text(&note, self.view.hands_on(&origin)))) };
        let said = match pasted {
            Some(Ok(())) => t.pick_pasted.to_owned(),
            refused => {
                self.view.copy_picked(picked.text(&note, false));
                refused.and_then(Result::err).map_or_else(|| t.pick_copied.to_owned(), t.pick_refused)
            }
        };
        picked.keep();
        self.leave_pick();
        if let Some(web) = &mut self.web {
            web.picking.say(said);
        }
        self.draw_web_soon();
    }

    /// Draws now, or with the next frame when one is on its way.
    pub fn draw_web_soon(&mut self) {
        if !self.frame_pending {
            self.draw();
        } else if let Some(web) = &mut self.web {
            web.stale = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked() -> Box<Picked> {
        let data = r#"{"rect":{"box":[0,0,9,9],"seen":[0,0,9,9],"own":[9,9]},"label":"b"}"#;
        Box::new(Picked::read(data).unwrap())
    }

    fn reading(at: (f64, f64)) -> Picking {
        let mut picking = Picking::new(None);
        picking.step = Step::Aim { at: Some(at), aim: None, reading: true };
        picking
    }

    #[test]
    fn an_answer_for_a_click_taken_back_is_not_the_next_clicks() {
        let mut picking = reading((5., 5.));
        assert_eq!(picking.answered(Found::Picked((1., 1.), picked())), Answered::Nothing);
        assert_eq!(picking.answered(Found::Missed((1., 1.))), Answered::Nothing);
        assert!(!picking.reviewing());
        assert_eq!(picking.answered(Found::Picked((5., 5.), picked())), Answered::Review);
        let mut picking = Picking::new(None);
        assert_eq!(picking.answered(Found::Picked((5., 5.), picked())), Answered::Nothing, "the mode is off");
    }
}
