//! The help page: what the terminal is, and its keys as the keymap has them now.

use subline_terminal_proto::{Color, flags};

use crate::bindings::{Action, Category, Keymap, Local};
use crate::lang::t;
use crate::tui::{ACCENT, Canvas, DIM, fit, more_marks, width, wrap};

/// The keys the page tells of, under their categories in this order; one turned off is left
/// out.
const OFTEN: &[Action] = {
    use Action::*;
    &[
        NewSession,
        Sessions,
        NextSession,
        PreviousSession,
        GoTo(1),
        LastSession,
        NextWaiting,
        RenameSession,
        EndSession,
        MoveSessionUp,
        MoveSessionDown,
        Sidebar,
        Split,
        SplitRight,
        SplitDown,
        SplitLeft,
        SplitUp,
        FocusLeft,
        FocusRight,
        FocusUp,
        FocusDown,
        NextPane,
        PromotePane,
        ZoomPane,
        ResizePanes,
        EqualizePanes,
        ClosePane,
        Find,
        Hints,
        ToggleWrap,
        ScrollPageUp,
        ScrollPageDown,
        ClearHistory,
        Copy,
        CopyWithoutIndent,
        SendSelection,
        Paste,
        SelectMode,
        History,
        PreviousCommand,
        NextCommand,
        CopyOutput,
        OpenOutput,
        Palette,
        OpenConfig,
        Help,
        NewWindow,
        FontBigger,
        FontSmaller,
        FontReset,
    ]
};

/// Each category's heading and the keys of `OFTEN` in it; one with none is left out.
fn sections() -> Vec<(&'static str, Vec<Action>)> {
    Category::ALL
        .into_iter()
        .map(|c| (c.name(), OFTEN.iter().copied().filter(|a| a.category() == c).collect::<Vec<_>>()))
        .filter(|(_, actions)| !actions.is_empty())
        .collect()
}

enum Line {
    Blank,
    Words(String),
    Heading(&'static str),
    Key(String, &'static str),
}

/// A heading's keys, bound ones only; none when all are turned off.
fn section(keymap: &Keymap, heading: &'static str, actions: &[Action]) -> Vec<Line> {
    let keys: Vec<Line> = actions
        .iter()
        .filter_map(|&a| {
            let key = keymap.short_of(a).or_else(|| inside_resizing(keymap, a))?;
            // The first of the nine stands for them all.
            let key = if a == Action::GoTo(1) { format!("{key}…9") } else { key };
            Some(Line::Key(key, (t().action)(a)))
        })
        .collect();
    if keys.is_empty() {
        return Vec::new();
    }
    [Line::Heading(heading), Line::Blank].into_iter().chain(keys).chain([Line::Blank]).collect()
}

/// The keys of `equalize-panes`, when it has none of its own, as `resize-panes`'s and then its
/// `resize-equalize`.
fn inside_resizing(keymap: &Keymap, a: Action) -> Option<String> {
    if a != Action::EqualizePanes {
        return None;
    }
    Some(format!("{} {}", keymap.short_of(Action::ResizePanes)?, keymap.short_of_local(Local::ResizeEqualize)?))
}

/// A column of the page is this many cells wide or more: narrower, the headings come one
/// under another.
const COLUMN: usize = 40;

/// The page's rows, each the lines side by side on it with the column each starts at and its
/// width: the words about the terminal, the keys in columns, the words after them.
fn rows(keymap: &Keymap, (left, right): (usize, usize)) -> Vec<Vec<(usize, usize, Line)>> {
    let room = right.saturating_sub(left);
    let whole = |line| vec![(left, room, line)];
    let words = |texts: &[&str]| texts.iter().flat_map(|text| wrap(text, room.min(100))).map(|line| whole(Line::Words(line))).collect::<Vec<_>>();
    let mut out = words(t().help_about);
    out.push(whole(Line::Blank));

    let sections: Vec<Vec<Line>> = sections().into_iter().map(|(heading, actions)| section(keymap, heading, &actions)).filter(|s| !s.is_empty()).collect();
    let count = (room / COLUMN).clamp(1, 2);
    let total: usize = sections.iter().map(Vec::len).sum();
    let mut columns: Vec<Vec<Line>> = (0..count).map(|_| Vec::new()).collect();
    let mut at = 0;
    for s in sections {
        // On to the next column once this one has its share.
        if at + 1 < count && columns[at].len() * count >= total {
            at += 1;
        }
        columns[at].extend(s);
    }
    let each = room / count;
    let tall = columns.iter().map(Vec::len).max().unwrap_or(0);
    let mut columns: Vec<_> = columns.into_iter().map(|c| c.into_iter().map(Some).chain(std::iter::repeat_with(|| None))).collect();
    for _ in 0..tall {
        out.push(columns.iter_mut().enumerate().filter_map(|(n, c)| Some((left + n * each, each.saturating_sub(2), c.next()??))).collect());
    }
    out.extend(words(t().help_more));
    out
}

/// Draws the page under the frame's top (the tabs), its rows from `first` on; how many rows
/// further it could go, and how many rows it shows.
pub(crate) fn draw<H: Copy>(c: &mut Canvas<H>, keymap: &Keymap, first: usize) -> (usize, usize) {
    let (cols, rows_all) = (c.cols, c.rows);
    let (top, bottom) = (3, rows_all - 2);
    let col = c.put(1, 2..cols - 1, "subline-terminal", ACCENT, Color::Background, flags::BOLD);
    c.put(1, col + 1..cols - 1, env!("CARGO_PKG_VERSION"), DIM, Color::Background, 0);
    c.put(2, 0..cols, &format!("├{}┤", "─".repeat(cols - 2)), DIM, Color::Background, 0);

    let page = rows(keymap, (3, cols.saturating_sub(3)));
    let room = bottom.saturating_sub(top);
    let most = page.len().saturating_sub(room);
    let first = first.min(most);
    let key_width = page.iter().flatten().filter_map(|(.., line)| if let Line::Key(key, _) = line { Some(width(key)) } else { None }).max().unwrap_or(0);
    for (n, row) in page.iter().enumerate().skip(first).take(room) {
        let r = top + n - first;
        for (x, w, line) in row {
            let end = (x + w).min(cols - 1);
            match line {
                Line::Blank => {}
                Line::Words(words) => {
                    c.put(r, *x..end, words, Color::Foreground, Color::Background, 0);
                }
                Line::Heading(name) => {
                    c.put(r, *x..end, name, ACCENT, Color::Background, flags::BOLD);
                }
                Line::Key(key, does) => {
                    c.put(r, *x..end, key, Color::Foreground, Color::Background, flags::BOLD);
                    let at = x + key_width + 2;
                    c.put(r, at..end, &fit(does, end.saturating_sub(at)), DIM, Color::Background, 0);
                }
            }
        }
    }
    more_marks(c, (top, bottom), cols - 1, first, page.len().saturating_sub(first + room));
    c.keys(rows_all - 1, 0..cols, &[("Esc", t().back, None), ("↑↓", t().scroll, None)]);
    (most, room)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::Combo;

    fn text(keymap: &Keymap, cols: usize, rows: usize, first: usize) -> (Vec<String>, usize) {
        let mut c = Canvas::<()>::new(cols, rows);
        let (most, _) = draw(&mut c, keymap, first);
        let line = |row: &[subline_terminal_proto::Cell]| row.iter().filter(|cell| cell.flags & flags::WIDE_SPACER == 0).map(|cell| cell.c).collect::<String>();
        (c.cells.chunks(cols).map(|row| line(row).trim_end().to_owned()).collect(), most)
    }

    #[test]
    fn the_keys_are_the_keymaps_and_one_turned_off_is_left_out() {
        let mut keymap = Keymap::default();
        let (page, _) = text(&keymap, 100, 60, 0);
        let all = page.join("\n");
        let help = keymap.short_of(Action::Help).unwrap();
        assert!(page.iter().any(|l| l.contains(&help) && l.contains("도움말")), "{all}");
        assert!(all.contains(&format!("{}…9", keymap.short_of(Action::GoTo(1)).unwrap())), "the nine as one: {all}");
        keymap.set(Action::Help, vec![Combo::parse("F1").unwrap()]);
        keymap.set(Action::NewWindow, vec![]);
        let (page, _) = text(&keymap, 100, 60, 0);
        assert!(page.iter().any(|l| l.contains("F1") && l.contains("도움말")), "{}", page.join("\n"));
        assert!(!page.join("\n").contains("새 창"), "{}", page.join("\n"));
    }

    #[test]
    fn making_the_panes_even_is_told_as_the_keys_inside_resize_panes_until_it_has_its_own() {
        let mut keymap = Keymap::default();
        let even = |keymap: &Keymap| text(keymap, 100, 80, 0).0.into_iter().find(|l| l.contains("pane 크기 고르게"));
        let inside = format!("{} S", keymap.short_of(Action::ResizePanes).unwrap());
        assert!(even(&keymap).is_some_and(|l| l.contains(&inside)), "{:?}", even(&keymap));
        keymap.set_local(Local::ResizeEqualize, vec![Combo::parse("E").unwrap()]);
        assert!(even(&keymap).is_some_and(|l| l.contains(&format!("{} E", keymap.short_of(Action::ResizePanes).unwrap()))));
        keymap.set(Action::EqualizePanes, vec![Combo::parse("F7").unwrap()]);
        assert!(even(&keymap).is_some_and(|l| l.contains("F7") && !l.contains(" E")), "its own key");
        keymap.set(Action::EqualizePanes, vec![]);
        keymap.set(Action::ResizePanes, vec![]);
        assert_eq!(even(&keymap), None, "no key to tell");
    }

    #[test]
    fn a_wide_page_has_two_columns_and_a_short_one_scrolls() {
        let keymap = Keymap::default();
        let (wide, most) = text(&keymap, 100, 60, 0);
        assert_eq!(most, 0, "all in sight");
        assert!(wide.iter().any(|l| l.contains("세션") && l.contains("선택과 복사")), "headings side by side: {}", wide.join("\n"));
        let (narrow, _) = text(&keymap, 50, 200, 0);
        assert!(!narrow.iter().any(|l| l.contains("세션") && l.contains("선택과 복사")), "one under another: {}", narrow.join("\n"));
        let (short, most) = text(&keymap, 100, 12, 0);
        assert!(most > 0 && short[10].contains("↓ +"), "{}", short.join("\n"));
        let (end, _) = text(&keymap, 100, 12, usize::MAX);
        assert!(end[2].contains("↑ +") && !end[10].contains("↓ +"), "held at the end: {}", end.join("\n"));
    }
}
