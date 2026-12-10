//! Picking what is on the screen with a key: each link, path and hash gets a letter or two,
//! drawn over its first cells, and typing them opens or copies it.

use subline_terminal_proto::{Cell, Color, Screen, flags};

use crate::{choice::choice, links::Spot};

/// The letters of the labels, the keys the fingers rest on.
const LETTERS: &[char] = &['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l'];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Hint {
    pub(crate) label: String,
    pub(crate) spot: Spot,
}

/// What typing did.
#[derive(Debug, PartialEq)]
pub(crate) enum Typed {
    /// A label so far: more letters to come.
    More,
    /// A spot was picked; to be copied whatever it is when Shift was held.
    Picked(Spot, bool),
    /// No label goes on like that.
    Nothing,
}

choice! {
    /// How the spots labelled are shown (the settings' `hints.style`).
    pub(crate) enum Style {
        /// A box round the label and the spot, which is underlined.
        #[default]
        Box = "box",
        /// The spot underlined, without a box.
        Underline = "underline",
        /// The label alone.
        Label = "label",
    }
}

choice! {
    /// The colour of the labels and boxes (the settings' `hints.color`): one of the colour
    /// theme's named colours, so it follows the theme.
    pub(crate) enum Tint {
        #[default]
        Yellow = "yellow",
        Red = "red",
        Green = "green",
        Blue = "blue",
        Magenta = "magenta",
        Cyan = "cyan",
    }
}

impl Tint {
    /// The named colour, as cells have it.
    pub(crate) fn color(self) -> Color {
        Color::Indexed(match self {
            Self::Red => 1,
            Self::Green => 2,
            Self::Yellow => 3,
            Self::Blue => 4,
            Self::Magenta => 5,
            Self::Cyan => 6,
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Hints {
    pub(crate) hints: Vec<Hint>,
    typed: String,
}

impl Hints {
    /// The spots labelled: one letter each while they are few, two from then on. With more than
    /// two letters name, those lowest on the screen keep their labels: the newest output.
    pub(crate) fn of(spots: Vec<Spot>) -> Self {
        let n = LETTERS.len();
        let skip = spots.len().saturating_sub(n * n);
        let spots: Vec<Spot> = spots.into_iter().skip(skip).collect();
        let two = spots.len() > n;
        let label = |i: usize| if two { [LETTERS[i / n], LETTERS[i % n]].iter().collect() } else { LETTERS[i].to_string() };
        Self { hints: spots.into_iter().enumerate().map(|(i, spot)| Hint { label: label(i), spot }).collect(), typed: String::new() }
    }

    pub(crate) fn typed(&mut self, text: &str) -> Typed {
        let copy = text.chars().any(char::is_uppercase);
        self.typed.push_str(&text.to_lowercase());
        if let Some(hint) = self.hints.iter().find(|h| h.label == self.typed) {
            return Typed::Picked(hint.spot.clone(), copy);
        }
        if self.hints.iter().any(|h| h.label.starts_with(&self.typed)) { Typed::More } else { Typed::Nothing }
    }

    /// The screen with each label in the cells before its spot, the spot underlined, and a box
    /// round each label and spot (rows of the screen, first and last column); the labels that
    /// no longer go on from what was typed are left out. A spot too near a row's start for its
    /// label moves every row right as far as that takes, while the labels are there.
    pub(crate) fn over(&self, screen: &Screen, style: Style, color: Color) -> (Screen, Vec<(usize, usize, usize)>) {
        let shown: Vec<&Hint> = self.hints.iter().filter(|h| h.label.starts_with(&self.typed)).collect();
        let first = |h: &Hint| h.spot.cells().first().copied();
        let shift = shown.iter().filter_map(|h| Some(h.label.chars().count().saturating_sub(first(h)?.1))).max().unwrap_or(0);
        let mut screen = screen.clone();
        let cols = screen.cols as usize;
        if shift > 0 {
            let blank = Cell { c: ' ', extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None };
            let wide = cols + shift;
            let mut cells = Vec::with_capacity(wide * screen.rows as usize);
            for row in screen.cells.chunks(cols.max(1)) {
                cells.extend(std::iter::repeat_n(blank.clone(), shift));
                cells.extend_from_slice(row);
            }
            (screen.cells, screen.cols) = (cells, wide as u16);
            screen.cursor.col += shift as u16;
        }
        let cols = screen.cols as usize;
        let mut boxes = Vec::new();
        for hint in shown {
            let spot: Vec<(usize, usize)> = hint.spot.cells().iter().map(|&(row, col)| (row, col + shift)).collect();
            let Some(&(row, col)) = spot.first() else { continue };
            for &(r, c) in spot.iter().filter(|_| style != Style::Label) {
                if let Some(cell) = screen.cells.get_mut(r * cols + c) {
                    cell.flags |= flags::UNDERLINE;
                }
            }
            let n = hint.label.chars().count();
            let from = col - n;
            for (i, letter) in hint.label.chars().enumerate() {
                let at = row * cols + from + i;
                // Half of a wide character goes: its other half is a space.
                let flags_at = screen.cells.get(at).map_or(0, |c| c.flags);
                if flags_at & flags::WIDE_SPACER != 0
                    && let Some(lead) = at.checked_sub(1).and_then(|l| screen.cells.get_mut(l))
                {
                    (lead.c, lead.extra, lead.flags) = (' ', None, lead.flags & !flags::WIDE);
                }
                if flags_at & flags::WIDE != 0
                    && let Some(spacer) = screen.cells.get_mut(at + 1)
                {
                    (spacer.c, spacer.flags) = (' ', 0);
                }
                let Some(cell) = screen.cells.get_mut(at) else { continue };
                (cell.c, cell.extra, cell.link, cell.underline) = (letter, None, None, None);
                (cell.fg, cell.bg) = (Color::Background, if i < self.typed.chars().count() { Color::Indexed(8) } else { color });
                cell.flags = flags::BOLD;
            }
            // A box a row: the label and the spot's first row, then each further row it wraps to.
            let mut rows: Vec<(usize, usize, usize)> = Vec::new();
            for &(r, c) in &spot {
                match rows.last_mut() {
                    Some(last) if last.0 == r => last.2 = last.2.max(c),
                    _ => rows.push((r, c, c)),
                }
            }
            if let Some(top) = rows.first_mut() {
                top.1 = from;
            }
            if style == Style::Box {
                boxes.extend(rows);
            }
        }
        (screen, boxes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(text: &str, col: usize) -> Spot {
        Spot::Hash(text.into(), (col..col + text.len()).map(|c| (0, c)).collect())
    }

    #[test]
    fn few_spots_have_a_letter_each_and_many_two() {
        let few = Hints::of(vec![hash("d3b1b4b", 0), hash("63d823f", 10)]);
        assert_eq!(few.hints.iter().map(|h| h.label.as_str()).collect::<Vec<_>>(), ["a", "s"]);
        let many = Hints::of((0..12).map(|i| hash("d3b1b4b", i * 8)).collect());
        assert_eq!(
            many.hints.iter().map(|h| h.label.as_str()).take(3).chain(many.hints.last().map(|h| h.label.as_str())).collect::<Vec<_>>(),
            ["aa", "as", "ad", "sd"]
        );
        let too_many = Hints::of((0..100).map(|i| hash("d3b1b4b", i * 8)).collect());
        assert_eq!(too_many.hints.len(), 81);
        assert_eq!(too_many.hints[0].spot, hash("d3b1b4b", 19 * 8), "the last of them are labelled");
    }

    fn screen(text: &str) -> Screen {
        use subline_terminal_proto::{Cursor, CursorShape, Modes};
        let cell = |c| Cell { c, extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None };
        let cells: Vec<Cell> = text.chars().map(cell).collect();
        let cursor = Cursor { col: 3, row: 0, shape: CursorShape::Block, visible: false, blinking: false };
        Screen {
            cols: cells.len() as u16,
            rows: 1,
            cells,
            cursor,
            modes: Modes::default(),
            offset: 0,
            history: 0,
            above: 0,
            links: Vec::new(),
            scrolled: 0,
            images: vec![],
        }
    }

    impl Hints {
        fn over_box(&self, screen: &Screen) -> (Screen, Vec<(usize, usize, usize)>) {
            self.over(screen, Style::Box, Color::Indexed(3))
        }
    }

    #[test]
    fn the_other_styles_have_no_box_and_the_label_alone_no_underline_in_the_colour_set() {
        let hints = Hints::of(vec![hash("63d823f", 4)]);
        let (under, boxes) = hints.over(&screen("123 63d823f "), Style::Underline, Tint::Cyan.color());
        assert_eq!((boxes.len(), under.cells[4].flags & flags::UNDERLINE, under.cells[3].bg), (0, flags::UNDERLINE, Color::Indexed(6)));
        let (label, boxes) = hints.over(&screen("123 63d823f "), Style::Label, Tint::default().color());
        assert_eq!((boxes.len(), label.cells[4].flags & flags::UNDERLINE, label.cells[3].bg), (0, 0, Color::Indexed(3)), "yellow unless another is set");
    }

    #[test]
    fn each_tint_is_a_named_colour_of_its_own() {
        let colors: Vec<Color> = Tint::ALL.iter().map(|t| t.color()).collect();
        assert!(colors.iter().all(|c| matches!(c, Color::Indexed(1..=6))), "{colors:?}");
        assert!(colors.iter().enumerate().all(|(i, c)| !colors[..i].contains(c)), "{colors:?}");
    }

    #[test]
    fn a_label_goes_in_the_cells_before_its_spot_which_stays_whole() {
        let hints = Hints::of(vec![hash("63d823f", 4)]);
        let (over, boxes) = hints.over_box(&screen("123 63d823f "));
        assert_eq!(over.text(), ["123a63d823f"], "in the cell just before it");
        assert_eq!((over.cells[2].bg, over.cells[3].bg, over.cells[4].flags & flags::UNDERLINE), (Color::Background, Color::Indexed(3), flags::UNDERLINE));
        assert_eq!(boxes, [(0, 3, 10)], "a box round the label and the spot");
        let two = Hints::of((0..10).map(|i| hash("63d823f", 4 + 9 * i)).collect());
        let wide = screen(&format!("123 {}", "63d823f  ".repeat(10)));
        assert!(two.over_box(&wide).0.text()[0].starts_with("12aa63d823f"), "{:?}", two.over_box(&wide).0.text());
    }

    #[test]
    fn a_spot_at_a_rows_start_moves_every_row_right_as_far_as_its_label_takes() {
        let hints = Hints::of((0..10).map(|i| hash("d3b1b4b", i * 9)).collect());
        let (over, boxes) = hints.over_box(&screen(&"d3b1b4b  ".repeat(10)));
        assert_eq!(over.cols, 92, "two cells more");
        assert!(over.text()[0].starts_with("aad3b1b4basd3b1b4b"), "{:?}", over.text());
        assert_eq!((over.cursor.col, boxes[0]), (5, (0, 0, 8)));
        let one = Hints::of(vec![hash("d3b1b4b", 0)]);
        assert_eq!(one.over_box(&screen("d3b1b4b x")).0.text(), ["ad3b1b4b x"]);
    }

    #[test]
    fn typing_a_label_picks_its_spot_and_shift_copies() {
        let mut hints = Hints::of(vec![hash("d3b1b4b", 0), hash("63d823f", 10)]);
        assert_eq!(hints.typed("s"), Typed::Picked(hash("63d823f", 10), false));
        let mut hints = Hints::of((0..12).map(|i| hash("d3b1b4b", i * 8)).collect());
        assert_eq!(hints.typed("a"), Typed::More);
        assert_eq!(hints.typed("D"), Typed::Picked(hash("d3b1b4b", 16), true));
        let mut hints = Hints::of(vec![hash("d3b1b4b", 0)]);
        assert_eq!(hints.typed("x"), Typed::Nothing);
    }
}
