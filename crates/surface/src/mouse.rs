//! The mouse as a program that asked for it hears it: xterm's buttons, in SGR form (1006) or
//! the old one, at 1-based cells of the screen shown, or its pixels (1016).

use subline_terminal_proto::Modes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    /// Motion with no button held.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Press,
    Release,
    Motion,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// The bytes for `event` of `button` at (col, row), counted from 0 (pixels when the program
/// asked for those); None when the program did not ask for that kind of event.
pub fn encode(button: Button, event: Event, (col, row): (usize, usize), m: Mods, modes: &Modes) -> Option<Vec<u8>> {
    if !modes.mouse {
        return None;
    }
    if event == Event::Motion && !(modes.mouse_motion || (modes.mouse_drag && button != Button::None)) {
        return None;
    }
    let mut b: u32 = match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::None => 3,
        Button::WheelUp => 64,
        Button::WheelDown => 65,
    };
    if event == Event::Motion {
        b += 32;
    }
    b += 4 * m.shift as u32 + 8 * m.alt as u32 + 16 * m.ctrl as u32;
    let (x, y) = (col + 1, row + 1);
    if modes.sgr_mouse || modes.sgr_pixels {
        let end = if event == Event::Release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{b};{x};{y}{end}").into_bytes());
    }
    // The old form has no release of a particular button, and no cells past 223.
    if event == Event::Release {
        b = (b & !3) | 3;
    }
    if x > 223 || y > 223 {
        return None;
    }
    Some(vec![0x1b, b'[', b'M', 32 + b as u8, 32 + x as u8, 32 + y as u8])
}

/// Shift reserves the gesture for the terminal, even when the program requests the mouse.
pub fn reports(modes: &Modes, shift: bool) -> bool {
    modes.mouse && !shift
}

/// A wheel movement either reaches the program or moves through terminal history.
#[derive(Debug, PartialEq)]
pub enum Wheel {
    Report(Button, usize),
    Arrows(Vec<u8>, usize),
    History,
}

/// Whether the wheel reaches the program rather than the terminal's history.
pub fn wheel_is_programs(modes: &Modes, shift: bool) -> bool {
    reports(modes, shift) || modes.alt_screen
}

/// Lines down, accumulating partial steps only when the program needs discrete events.
pub fn wheel(modes: &Modes, shift: bool, remainder: &mut f64, lines: f64) -> Wheel {
    use crate::keys::{self, Keysym, Modifiers};
    if !wheel_is_programs(modes, shift) {
        return Wheel::History;
    }
    let report = reports(modes, shift);
    *remainder += lines;
    let whole = remainder.trunc();
    *remainder -= whole;
    let count = whole.abs() as usize;
    if report {
        Wheel::Report(if whole < 0.0 { Button::WheelUp } else { Button::WheelDown }, count)
    } else {
        let key = if whole < 0.0 { Keysym::Up } else { Keysym::Down };
        Wheel::Arrows(keys::encode(key, None, &Modifiers::default(), modes).unwrap_or_default(), count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_respects_shift_and_preserves_partial_reports() {
        let mut pending = 0.0;
        let mut modes = Modes { mouse: true, ..Modes::default() };
        assert_eq!(wheel(&modes, false, &mut pending, -0.75), Wheel::Report(Button::WheelDown, 0));
        assert_eq!(wheel(&modes, true, &mut pending, 1.0), Wheel::History);
        assert_eq!(wheel(&modes, false, &mut pending, -0.25), Wheel::Report(Button::WheelUp, 1));
        modes.alt_screen = true;
        assert_eq!(wheel(&modes, true, &mut pending, 2.0), Wheel::Arrows(b"\x1b[B".to_vec(), 2));
    }

    #[test]
    fn sgr_and_the_old_form() {
        let sgr = Modes { mouse: true, sgr_mouse: true, ..Modes::default() };
        let old = Modes { mouse: true, ..Modes::default() };
        let none = Mods::default();
        let text = |b: Option<Vec<u8>>| b.map(|b| String::from_utf8_lossy(&b).into_owned());
        assert_eq!(text(encode(Button::Left, Event::Press, (4, 2), none, &sgr)).as_deref(), Some("\x1b[<0;5;3M"));
        assert_eq!(text(encode(Button::Left, Event::Release, (4, 2), none, &sgr)).as_deref(), Some("\x1b[<0;5;3m"));
        assert_eq!(text(encode(Button::WheelDown, Event::Press, (0, 0), Mods { ctrl: true, ..none }, &sgr)).as_deref(), Some("\x1b[<81;1;1M"));
        assert_eq!(encode(Button::Left, Event::Press, (4, 2), none, &old), Some(vec![0x1b, b'[', b'M', 32, 37, 35]));
        assert_eq!(encode(Button::Right, Event::Release, (0, 0), none, &old), Some(vec![0x1b, b'[', b'M', 35, 33, 33]));
        assert_eq!(encode(Button::Left, Event::Press, (300, 0), none, &old), None);
        let pixels = Modes { sgr_pixels: true, ..old };
        assert_eq!(text(encode(Button::Left, Event::Press, (300, 41), none, &pixels)).as_deref(), Some("\x1b[<0;301;42M"));
    }

    #[test]
    fn motion_only_when_asked() {
        let click = Modes { mouse: true, sgr_mouse: true, ..Modes::default() };
        let drag = Modes { mouse_drag: true, ..click };
        let any = Modes { mouse_motion: true, ..click };
        let none = Mods::default();
        assert_eq!(encode(Button::Left, Event::Motion, (1, 1), none, &click), None);
        assert_eq!(encode(Button::Left, Event::Motion, (1, 1), none, &drag), Some(b"\x1b[<32;2;2M".to_vec()));
        assert_eq!(encode(Button::None, Event::Motion, (1, 1), none, &drag), None);
        assert_eq!(encode(Button::None, Event::Motion, (1, 1), none, &any), Some(b"\x1b[<35;2;2M".to_vec()));
        assert_eq!(encode(Button::Left, Event::Press, (1, 1), none, &Modes::default()), None);
    }
}
