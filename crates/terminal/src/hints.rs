//! Picking what is on the screen with a key: each link, path and hash gets a letter or two,
//! drawn over its first cells, and typing them opens or copies it.

use subline_terminal_proto::{Color, Screen, flags};

use crate::links::Spot;

/// The letters of the labels, the keys the fingers rest on.
const LETTERS: &[char] = &['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l'];

#[derive(Debug, Clone, PartialEq)]
pub struct Hint {
    pub label: String,
    pub spot: Spot,
}

/// What typing did.
#[derive(Debug, PartialEq)]
pub enum Typed {
    /// A label so far: more letters to come.
    More,
    /// A spot was picked; to be copied whatever it is when Shift was held.
    Picked(Spot, bool),
    /// No label goes on like that.
    Nothing,
}

#[derive(Debug, Default)]
pub struct Hints {
    pub hints: Vec<Hint>,
    typed: String,
}

impl Hints {
    /// The spots labelled: one letter each while they are few, two from then on. With more than
    /// two letters name, those lowest on the screen keep their labels: the newest output.
    pub fn of(spots: Vec<Spot>) -> Self {
        let n = LETTERS.len();
        let skip = spots.len().saturating_sub(n * n);
        let spots: Vec<Spot> = spots.into_iter().skip(skip).collect();
        let two = spots.len() > n;
        let label = |i: usize| if two { [LETTERS[i / n], LETTERS[i % n]].iter().collect() } else { LETTERS[i].to_string() };
        Self { hints: spots.into_iter().enumerate().map(|(i, spot)| Hint { label: label(i), spot }).collect(), typed: String::new() }
    }

    pub fn typed(&mut self, text: &str) -> Typed {
        let copy = text.chars().any(char::is_uppercase);
        self.typed.push_str(&text.to_lowercase());
        if let Some(hint) = self.hints.iter().find(|h| h.label == self.typed) {
            return Typed::Picked(hint.spot.clone(), copy);
        }
        if self.hints.iter().any(|h| h.label.starts_with(&self.typed)) { Typed::More } else { Typed::Nothing }
    }

    /// The screen with the spots underlined and each label over its spot's first cells; the
    /// labels that no longer go on from what was typed are left out.
    pub fn over(&self, screen: &Screen) -> Screen {
        let mut screen = screen.clone();
        let cols = screen.cols as usize;
        for hint in self.hints.iter().filter(|h| h.label.starts_with(&self.typed)) {
            for &(row, col) in hint.spot.cells() {
                if let Some(cell) = screen.cells.get_mut(row * cols + col) {
                    cell.flags |= flags::UNDERLINE;
                }
            }
            for (i, (letter, &(row, col))) in hint.label.chars().zip(hint.spot.cells()).enumerate() {
                let Some(cell) = screen.cells.get_mut(row * cols + col) else { continue };
                // A wide character under a letter gives its second cell back.
                let wide = cell.flags & flags::WIDE != 0;
                let done = i < self.typed.len();
                (cell.c, cell.extra, cell.link) = (letter, None, None);
                (cell.fg, cell.bg) = (Color::Background, if done { Color::Indexed(8) } else { Color::Indexed(3) });
                cell.flags = flags::BOLD;
                if let Some(spacer) = screen.cells.get_mut(row * cols + col + 1).filter(|_| wide) {
                    (spacer.c, spacer.flags) = (' ', 0);
                }
            }
        }
        screen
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

    #[test]
    fn the_labels_are_drawn_over_the_first_cells_of_their_spots() {
        use subline_terminal_proto::{Cell, Cursor, CursorShape, Modes};
        let cell = |c| Cell { c, extra: None, fg: Color::Foreground, bg: Color::Background, flags: 0, underline: None, link: None };
        let cells: Vec<Cell> = "d3b1b4b a 63d823f   ".chars().map(cell).collect();
        let cursor = Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: false, blinking: false };
        let screen = Screen {
            cols: 20,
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
        };
        let hints = Hints::of(vec![hash("d3b1b4b", 0), hash("63d823f", 10)]);
        let over = hints.over(&screen);
        assert_eq!(over.text(), ["a3b1b4b a s3d823f"]);
        assert_eq!((over.cells[0].bg, over.cells[1].flags & flags::UNDERLINE, over.cells[8].flags), (Color::Indexed(3), flags::UNDERLINE, 0));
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
