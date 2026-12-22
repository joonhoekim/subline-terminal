//! Finding in the session's lines: the bar's query, what the daemon found (the newest first),
//! and which of it is shown.

use subline_terminal_proto::{FindBy, Found, Match, Request, Screen, Unfound};

#[derive(Debug, Default)]
pub(crate) struct Find {
    pub(crate) query: String,
    pub(crate) by: FindBy,
    pub(crate) matches: Vec<Match>,
    pub(crate) current: usize,
    /// Why there are no matches, or not all.
    pub(crate) why: Option<Unfound>,
}

impl Find {
    /// The daemon asked for what is looked for now.
    pub(crate) fn ask(&self) -> Request {
        Request::Find { query: self.query.clone(), by: self.by }
    }

    pub(crate) fn came(&mut self, found: Found) {
        (self.matches, self.why, self.current) = (found.matches, found.why, 0);
    }

    /// The bar's words, with what the input method is composing after the query.
    pub(crate) fn label(&self, preedit: &str) -> String {
        let t = crate::lang::t();
        let mut count = match (self.query.is_empty(), self.matches.len()) {
            (true, _) => String::new(),
            (false, 0) => t.find_none.into(),
            (false, n) => format!("  {}/{n}", self.current + 1),
        };
        match &self.why {
            _ if self.query.is_empty() => {}
            Some(Unfound::Pattern(why)) => count = format!("  ⚠ {why}"),
            Some(Unfound::TooLong) => count += &format!("  ⚠ {}", t.find_slow),
            None => {}
        }
        let by: Vec<&str> = [(self.by.regex, t.find_regex), (self.by.case, t.find_case)].into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect();
        let by = if by.is_empty() { String::new() } else { format!(" ({})", by.join(", ")) };
        (t.find_label)(&by, &format!("{}{preedit}", self.query), &count)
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
            ..Find::default()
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

    #[test]
    fn the_bar_says_how_it_looks_and_why_it_found_nothing() {
        let t = crate::lang::t();
        let mut f = Find { query: "(a".into(), by: FindBy { regex: true, case: true }, ..Find::default() };
        f.came(Found { matches: vec![], why: Some(Unfound::Pattern("unclosed group".into())) });
        assert_eq!(f.label(""), (t.find_label)(&format!(" ({}, {})", t.find_regex, t.find_case), "(a", "  ⚠ unclosed group"));
        f.came(Found { matches: vec![Match { line: 0, col: 0, len: 1 }], why: Some(Unfound::TooLong) });
        assert!(f.label("").ends_with(&format!("  1/1  ⚠ {}", t.find_slow)));
    }
}
