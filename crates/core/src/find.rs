//! Finding in the session's lines: the bar's query, what the daemon found (the newest first),
//! and which of it is shown.

use subline_terminal_proto::{Match, Screen};

#[derive(Debug, Default)]
pub(crate) struct Find {
    pub(crate) query: String,
    pub(crate) matches: Vec<Match>,
    pub(crate) current: usize,
}

impl Find {
    /// The bar's words, with what the input method is composing after the query.
    pub(crate) fn label(&self, preedit: &str) -> String {
        let count = match (self.query.is_empty(), self.matches.len()) {
            (true, _) => String::new(),
            (false, 0) => crate::lang::t().find_none.into(),
            (false, n) => format!("  {}/{n}", self.current + 1),
        };
        (crate::lang::t().find_label)(&format!("{}{preedit}", self.query), &count)
    }

    pub(crate) fn shown(&self) -> Option<Match> {
        self.matches.get(self.current).copied()
    }

    /// The matches on `screen` as (row, first col, last col, the one shown).
    pub(crate) fn on_screen(&self, screen: &Screen) -> Vec<(usize, usize, usize, bool)> {
        let rows = screen.rows as usize;
        self.matches
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let up = m.line.checked_sub(screen.offset)?;
                let row = (rows - 1).checked_sub(up)?;
                Some((row, m.col as usize, (m.col + m.len).saturating_sub(1) as usize, i == self.current))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_land_on_the_rows_shown() {
        let f = Find {
            query: "x".into(),
            matches: vec![Match { line: 0, col: 2, len: 3 }, Match { line: 5, col: 0, len: 1 }, Match { line: 30, col: 0, len: 1 }],
            current: 1,
        };
        let screen = Screen {
            cols: 10,
            rows: 6,
            cells: vec![],
            cursor: subline_terminal_proto::Cursor { col: 0, row: 0, shape: subline_terminal_proto::CursorShape::Block, visible: false, blinking: false },
            modes: Default::default(),
            offset: 2,
            history: 40,
            above: 1,
            links: vec![],
            scrolled: 0,
            images: vec![],
        };
        assert_eq!(f.on_screen(&screen), [(2, 0, 0, true)]);
        assert_eq!(f.label(""), "찾기: x▏  2/3");
        assert_eq!(f.label("한"), "찾기: x한▏  2/3");
    }
}
