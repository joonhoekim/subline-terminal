//! Choosing a colour on the settings page: OKLCH's lightness, chroma and hue as three bars that
//! the keys and the pointer move. The colour they make, brought into sRGB, is the value being
//! typed, so the window shows it and Enter keeps it as a colour typed; the bars are drawn with
//! the hex value and the contrast beside them.

use subline_terminal_proto::{Color, flags};

use super::{Hit, Settings};
use crate::{
    bindings::{Local, Place},
    config::{self, Kind},
    keys::{Keysym, Modifiers},
    lang::t,
    palette::{self, Lch},
    tui::{ACCENT, Canvas, DIM, YELLOW},
};

/// The bars' far ends: lightness, chroma (sRGB's deepest colours are about 0.32), hue. Each
/// begins at 0.
const ENDS: [f64; 3] = [1.0, 0.33, 360.0];

/// A step of ←→ on each bar.
const STEPS: [f64; 3] = [0.01, 0.005, 2.0];

/// How many steps a step with Shift is.
const FAR: f64 = 5.0;

/// Less chroma than this is a grey, whose hue is none: the one before is kept.
const GREY: f64 = 1e-3;

/// The rows the bars take: the colour and its contrast, a row between, and a name and a strip
/// for each bar.
pub(super) const ROWS: usize = 8;

/// The lightness, chroma and hue chosen, and the bar the keys move.
pub(super) struct Bars {
    /// As chosen: the chroma may be more than sRGB has at that lightness and hue.
    pub(super) lch: Lch,
    pub(super) bar: usize,
}

impl Bars {
    pub(super) fn of(rgb: [u8; 3]) -> Self {
        let [l, c, h] = palette::oklch(rgb);
        Self { lch: [l, c, if c < GREY { 0.0 } else { h }], bar: 0 }
    }

    /// At the colour typed; a grey keeps the hue.
    fn follow(&mut self, rgb: [u8; 3]) {
        let [l, c, h] = palette::oklch(rgb);
        self.lch = [l, c, if c < GREY { self.lch[2] } else { h }];
    }

    /// The chosen bar moved `steps` of its steps (less than 0: to the left): the hue round, the
    /// others kept within their ends.
    fn moved(&mut self, steps: f64) {
        let i = self.bar;
        let v = self.lch[i] + steps * STEPS[i];
        self.lch[i] = if i == 2 { v.rem_euclid(ENDS[2]) } else { v.clamp(0.0, ENDS[i]) };
    }

    /// The colour as sRGB has it.
    pub(super) fn rgb(&self) -> [u8; 3] {
        palette::srgb(self.lch).0
    }
}

fn cell_color([r, g, b]: [u8; 3]) -> Color {
    Color::Rgb(r, g, b)
}

impl Settings {
    /// The bars, while a colour is chosen on them.
    pub(super) fn picking(&self) -> Option<&Bars> {
        self.bars.as_ref().filter(|_| self.tinting())
    }

    /// The bars at the colour typed, when it reads as one.
    pub(super) fn follow_typed(&mut self) {
        let typed = self.editing.as_deref().and_then(config::hex_bytes).filter(|_| self.tinting());
        if let (Some(rgb), Some(bars)) = (typed, self.bars.as_mut()) {
            bars.follow(rgb);
        }
    }

    /// The value typed made the bars' colour.
    fn retint(&mut self) {
        if let Some(bars) = &self.bars {
            self.editing = Some(config::hex_text(bars.rgb()));
            self.line_error = None;
        }
    }

    /// A key of the bars' (`[keys]`' `settings-color-…`): a bar chosen, or the chosen one moved.
    /// Pressed with Shift and not bound with it, a key does what it does without, five steps at
    /// once. False when no colour is chosen on the bars or the key is none of theirs.
    pub(super) fn bar_key(&mut self, sym: Keysym, m: &Modifiers) -> bool {
        if self.picking().is_none() || sym.is_modifier_key() {
            return false;
        }
        let bound = self.keymap.local(Place::Color, sym, m).map(|l| (l, 1.0));
        let unshifted = || self.keymap.local(Place::Color, sym, &Modifiers { shift: false, ..*m }).map(|l| (l, FAR));
        let Some((local, times)) = bound.or_else(|| m.shift.then(unshifted).flatten()) else { return false };
        let Some(bars) = self.bars.as_mut() else { return false };
        match local {
            Local::SettingsColorUp => bars.bar = bars.bar.saturating_sub(1),
            Local::SettingsColorDown => bars.bar = (bars.bar + 1).min(2),
            Local::SettingsColorLess => bars.moved(-times),
            Local::SettingsColorMore => bars.moved(times),
            _ => return false,
        }
        self.retint();
        true
    }

    /// A press on cell `cell` of the `cells` of bar `bar`: that bar chosen, at that value.
    pub(super) fn press_bar(&mut self, bar: usize, cell: usize, cells: usize) {
        if self.picking().is_none() {
            return;
        }
        if let Some(bars) = self.bars.as_mut() {
            bars.bar = bar;
            bars.lch[bar] = cell.min(cells - 1) as f64 / cells.saturating_sub(1).max(1) as f64 * ENDS[bar];
        }
        self.retint();
    }

    /// The contrast of `rgb`, the colour at `key`, against the background (the background's,
    /// against the text), and whether it is under what that colour wants: 4.5 for text and its
    /// background, 3 for the cursor and the named colours, nothing for the selection.
    fn contrast_of(&self, key: &str, rgb: [u8; 3]) -> Option<(f32, bool)> {
        let against = if key == "colors.background" { "colors.foreground" } else { "colors.background" };
        let other = config::hex_bytes(&self.theme.as_ref().ok()?.color_theme.value(against)?)?;
        let float = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.0);
        let ratio = palette::contrast(float(rgb), float(other));
        let wanted = match key {
            "colors.foreground" | "colors.background" => Some(4.5),
            "colors.selection" => None,
            _ => Some(3.0),
        };
        Some((ratio, wanted.is_some_and(|w| ratio < w)))
    }

    /// The bars from row `r` in the columns `x..end`, while a colour is chosen on them; the row
    /// after.
    pub(super) fn draw_bars<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, mut r: usize, (x, end): (usize, usize)) -> usize {
        let (Some(bars), Some(e)) = (self.picking(), self.chosen()) else { return r };
        if !matches!(e.kind, Kind::Color { .. } | Kind::Colors) {
            return r;
        }
        let (rgb, used) = palette::srgb(bars.lch);
        let col = c.put(r, x..end, "██", cell_color(rgb), Color::Background, 0);
        let col = c.put(r, col + 1..end, &config::hex_text(rgb), Color::Foreground, Color::Background, flags::BOLD);
        if let Some((ratio, low)) = self.contrast_of(&self.target(e), rgb) {
            let col = c.put(r, col + 2..end, &format!("{} {ratio:.1}:1", t().contrast), if low { YELLOW } else { DIM }, Color::Background, 0);
            if low {
                c.put(r, col + 1..end, "⚠", YELLOW, Color::Background, flags::BOLD);
            }
        }
        r += 2;
        for (i, name) in [t().lightness, t().chroma, t().hue].into_iter().enumerate() {
            let chosen = i == bars.bar;
            let col = c.put(r, x..end, if chosen { "▸ " } else { "  " }, ACCENT, Color::Background, flags::BOLD);
            let col = c.put(r, col..end, name, if chosen { ACCENT } else { Color::Foreground }, Color::Background, if chosen { flags::BOLD } else { 0 });
            let value = match i {
                0 => format!("{:.2}", bars.lch[0]),
                1 => format!("{:.3}", bars.lch[1]),
                _ => format!("{:.0}°", bars.lch[2]),
            };
            let col = c.put(r, col + 1..end, &value, Color::Foreground, Color::Background, 0);
            if i == 1 && used < bars.lch[1] - GREY / 10.0 {
                c.put(r, col + 1..end, &format!("→ {used:.3}"), YELLOW, Color::Background, 0);
            }
            r += 1;
            self.draw_strip(c, r, (x + 2, end), bars, i);
            r += 1;
        }
        r
    }

    /// Bar `i` as a strip in row `r`: each cell its value's colour at the other two as they
    /// are, `░` where sRGB has it only with less chroma, and `┃` at the value chosen.
    fn draw_strip<H: Copy + From<Hit>>(&self, c: &mut Canvas<H>, r: usize, (from, end): (usize, usize), bars: &Bars, i: usize) {
        let cells = end.saturating_sub(from);
        if cells < 2 {
            return;
        }
        let at = ((bars.lch[i] / ENDS[i]).clamp(0.0, 1.0) * (cells - 1) as f64).round() as usize;
        for k in 0..cells {
            let mut lch = bars.lch;
            lch[i] = k as f64 / (cells - 1) as f64 * ENDS[i];
            let (rgb, used) = palette::srgb(lch);
            let colour = cell_color(rgb);
            if k == at {
                let float = rgb.map(|v| f32::from(v) / 255.0);
                let ink = if palette::contrast(float, [0.0; 3]) > palette::contrast(float, [1.0; 3]) { Color::Rgb(0, 0, 0) } else { Color::Rgb(255, 255, 255) };
                c.put(r, from + k..end, "┃", ink, colour, flags::BOLD);
            } else if used < lch[1] - GREY / 10.0 {
                c.put(r, from + k..end, "░", colour, Color::Background, 0);
            } else {
                c.put(r, from + k..end, "█", colour, Color::Background, 0);
            }
            c.hit(r, from + k..from + k + 1, H::from(Hit::Bar(i, k, cells)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{
        Done,
        tests::{choose, fresh, key, page, typing},
    };
    use crate::{bindings::Combo, color_themes, tui::width};

    fn shift() -> Modifiers {
        Modifiers { shift: true, ..Default::default() }
    }

    /// The colour the window is shown at `key`, as `done` asks.
    fn shown(done: Option<Done>, key: &str) -> [u8; 3] {
        match done {
            Some(Done::Colors(Some(color_theme))) => config::hex_bytes(&color_theme.value(key).unwrap()).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn near(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() < by
    }

    /// A page on `one-dark` with the bars opened over `colors.cursor`.
    fn picking_cursor() -> (Settings, std::path::PathBuf, color_themes::ColorTheme) {
        let (mut s, path) = page("[colors]\ntheme = \"one-dark\"\n");
        let one_dark = color_themes::load("one-dark").unwrap();
        choose(&mut s, "colors.cursor");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Colors(Some(one_dark.clone()))));
        (s, path, one_dark)
    }

    /// The bars opened and red typed: `lch` is red's.
    fn picking_red() -> (Settings, [f64; 3]) {
        let (mut s, _, _) = picking_cursor();
        for _ in 0..7 {
            key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        }
        typing(&mut s, "#ff0000");
        (s, palette::oklch([255, 0, 0]))
    }

    #[test]
    fn the_bars_open_at_the_colour_with_the_lightness_chosen() {
        let (s, _, one_dark) = picking_cursor();
        let opened = palette::oklch(config::hex_bytes(&one_dark.cursor).unwrap());
        assert_eq!((s.picking().map(|b| (b.lch, b.bar))), Some((opened, 0)), "at the colour, the lightness chosen");
    }

    #[test]
    fn the_bars_follow_a_colour_typed() {
        let (s, red) = picking_red();
        assert_eq!(s.picking().unwrap().lch, red);
    }

    #[test]
    fn right_steps_the_lightness_and_with_shift_five() {
        let (mut s, red) = picking_red();
        let none = Modifiers::default();
        let l = |done| palette::oklch(shown(done, "colors.cursor"))[0];
        assert!(near(l(key(&mut s, Keysym::Right, None, none)), red[0] + 0.01, 0.004));
        assert!(near(l(key(&mut s, Keysym::Right, None, shift())), red[0] + 0.06, 0.004));
        assert!(near(s.picking().unwrap().lch[0], red[0] + 0.06, 1e-9), "the value chosen, not the bytes'");
    }

    #[test]
    fn down_goes_to_the_chroma_and_left_takes_a_step_off() {
        let (mut s, red) = picking_red();
        let none = Modifiers::default();
        key(&mut s, Keysym::Down, None, none);
        key(&mut s, Keysym::Left, None, none);
        assert!(near(s.picking().unwrap().lch[1], red[1] - 0.005, 1e-9));
    }

    #[test]
    fn the_hue_goes_round_past_0_and_the_last_bar_stays_the_last() {
        let (mut s, _) = picking_red();
        let none = Modifiers::default();
        key(&mut s, Keysym::Down, None, none);
        key(&mut s, Keysym::Down, None, none);
        key(&mut s, Keysym::Down, None, none);
        assert_eq!(s.picking().unwrap().bar, 2, "the last bar stays the last");
        s.act(Hit::Bar(2, 0, 30));
        key(&mut s, Keysym::Left, None, none);
        assert!(near(s.picking().unwrap().lch[2], 358.0, 1e-9));
    }

    #[test]
    fn the_bars_line_says_the_value_and_the_buttons_say_the_keys() {
        let (s, _) = picking_red();
        assert_eq!(s.line().0, format!("값 › {}", config::hex_text(s.picking().unwrap().rgb())));
        assert_eq!(s.buttons().iter().map(|b| b.1).collect::<Vec<_>>(), [t().this_one, t().stop, t().bar, t().far, t().nudge]);
        assert_eq!(s.buttons()[2].0, "↑↓");
    }

    #[test]
    fn esc_puts_back_the_windows_own_colours_and_writes_nothing() {
        let (mut s, path, _) = picking_cursor();
        assert_eq!(key(&mut s, Keysym::Escape, None, Modifiers::default()), Some(Done::Colors(None)));
        assert!(std::fs::read_to_string(&path).unwrap() == "[colors]\ntheme = \"one-dark\"\n" && !s.previewing());
    }

    #[test]
    fn a_press_on_a_bar_chooses_the_value_at_that_cell_and_keeps_the_chroma() {
        let (mut s, _, one_dark) = picking_cursor();
        let opened = palette::oklch(config::hex_bytes(&one_dark.cursor).unwrap());
        assert_eq!(shown(s.act(Hit::Bar(0, 0, 20)), "colors.cursor"), [0; 3], "no lightness: black");
        assert_eq!(s.picking().unwrap().lch[1], opened[1], "the chroma kept for when there is room again");
    }

    #[test]
    fn enter_keeps_what_the_bars_made_in_a_theme_of_ones_own() {
        fresh("one-dark");
        let (mut s, path, _) = picking_cursor();
        s.act(Hit::Bar(0, 15, 20));
        let made = s.picking().unwrap().rgb();
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        assert_eq!(color_themes::load("one-dark-custom").unwrap().cursor, config::hex_text(made));
        assert!(std::fs::read_to_string(&path).unwrap().contains("theme = \"one-dark-custom\""));
        fresh("one-dark");
    }

    #[test]
    fn the_bars_keys_are_the_keys_settings_and_shift_with_one_not_bound_with_it_is_five_steps() {
        let (mut s, _, _) = picking_cursor();
        let none = Modifiers::default();
        s.keymap.set_local(Local::SettingsColorMore, vec![Combo::parse("L").unwrap()]);
        let before = s.picking().unwrap().lch[0];
        key(&mut s, Keysym::Right, None, none);
        assert_eq!(s.picking().unwrap().lch[0], before, "→ is no longer the bars'");
        key(&mut s, Keysym::L, Some("L"), shift());
        assert!(near(s.picking().unwrap().lch[0], before + 0.05, 1e-9));
    }

    #[test]
    fn a_number_being_typed_has_no_bars_and_the_arrows_are_not_taken() {
        let (mut s, _) = page("[colors]\ntheme = \"one-dark\"\n");
        choose(&mut s, "size");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert_eq!(key(&mut s, Keysym::Up, None, Modifiers::default()), None);
        assert_eq!(s.editing.as_deref(), Some("14"));
    }

    /// The page drawn `cols` wide, a line a row.
    fn drawn(s: &Settings, cols: usize) -> (Canvas<Hit>, Vec<String>) {
        let mut c = Canvas::<Hit>::new(cols, 40);
        s.draw(&mut c, 3);
        let rows = c.cells.chunks(cols).map(|r| r.iter().filter(|c| c.flags & flags::WIDE_SPACER == 0).map(|c| c.c).collect()).collect();
        (c, rows)
    }

    /// `nord`'s foreground with the bars opened and a chroma pressed that sRGB does not have.
    fn picking_beyond_srgb() -> (Settings, color_themes::ColorTheme) {
        let (mut s, _) = page("[colors]\ntheme = \"nord\"\n");
        let nord = color_themes::load("nord").unwrap();
        choose(&mut s, "colors.foreground");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        s.bars.as_mut().unwrap().lch = [0.9, 0.05, 145.0];
        s.act(Hit::Bar(1, 9, 10));
        (s, nord)
    }

    #[test]
    fn a_colour_outside_srgb_has_less_chroma_than_chosen() {
        let (s, _) = picking_beyond_srgb();
        let bars = s.picking().unwrap();
        assert_eq!(bars.lch[1], 0.33, "the chroma chosen");
        let (rgb, used) = palette::srgb(bars.lch);
        assert!(used < 0.33 && config::hex_bytes(s.editing.as_deref().unwrap()) == Some(rgb), "brought into sRGB");
    }

    #[test]
    fn the_bars_show_where_the_chroma_was_brought_to_and_shade_what_srgb_lacks() {
        let (s, _) = picking_beyond_srgb();
        let (_, used) = palette::srgb(s.picking().unwrap().lch);
        let (c, rows) = drawn(&s, 110);
        assert!(rows.join("\n").contains(&format!("→ {used:.3}")), "where the chroma was brought to");
        assert_eq!(c.cells.iter().filter(|c| c.c == '┃').count(), 3, "a mark on each bar");
        assert!(c.cells.iter().any(|c| c.c == '░'), "outside sRGB, shaded");
    }

    #[test]
    fn the_contrast_with_the_background_is_beside_the_colour() {
        let (s, nord) = picking_beyond_srgb();
        let (rgb, _) = palette::srgb(s.picking().unwrap().lch);
        let (_, rows) = drawn(&s, 110);
        let all = rows.join("\n");
        let ratio = palette::contrast(rgb.map(|v| f32::from(v) / 255.0), config::hex(&nord.background).unwrap());
        assert!(all.contains(&format!("대비 {ratio:.1}:1")) && !all.contains('⚠'), "{all}");
    }

    #[test]
    fn the_lightness_bar_presses_across_its_cells() {
        let (s, _) = picking_beyond_srgb();
        let (c, rows) = drawn(&s, 110);
        let hits: Vec<Hit> =
            (0..110).filter_map(|col| rows.iter().enumerate().find_map(|(r, _)| c.at(r, col).filter(|h| matches!(h, Hit::Bar(0, ..))))).collect();
        assert!(hits.len() > 20, "the lightness bar presses across its cells");
    }

    /// The same, and the background's colour typed as the text.
    fn typed_background() -> Settings {
        let (mut s, nord) = picking_beyond_srgb();
        for _ in 0..7 {
            key(&mut s, Keysym::BackSpace, None, Modifiers::default());
        }
        typing(&mut s, &nord.background);
        s
    }

    #[test]
    fn a_contrast_under_4_5_is_marked() {
        let (_, rows) = drawn(&typed_background(), 110);
        let all = rows.join("\n");
        assert!(all.contains("대비 1.0:1 ⚠"), "{all}");
    }

    #[test]
    fn a_short_page_ends_the_bars_column_at_its_bottom() {
        let s = typed_background();
        let mut c = Canvas::<Hit>::new(110, 24);
        s.draw(&mut c, 3);
        let bottom: String = c.cells[22 * 110..].iter().map(|c| c.c).collect();
        assert!(!bottom.contains("rrggbb"), "{bottom}");
    }

    #[test]
    fn a_narrow_page_has_the_bars_cover_the_lists_bottom_where_a_press_does_nothing_else() {
        let (c, rows) = drawn(&typed_background(), 60);
        let at = rows.iter().position(|r| r.contains(t().lightness)).unwrap();
        assert!(at > 20 && rows[at + 1].contains('┃'), "{rows:#?}");
        assert_eq!(c.at(at, 1), Some(Hit::Bars));
        assert!(width(&rows[at + 1]) <= 60);
    }
}
