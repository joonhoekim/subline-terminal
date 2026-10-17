//! Links on the screen: hyperlinks the program marked (OSC 8), and addresses written out in the
//! text.

use subline_terminal_proto::{Screen, flags};

const SCHEMES: &[&str] = &["https://", "http://", "file://", "ftp://", "mailto:"];

/// What may end an address written in the text but is more likely the sentence's.
const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', '\'', '"', ')', ']', '}', '>'];

fn breaks(c: char) -> bool {
    c.is_whitespace() || "<>\"'`|{}^\\".contains(c) || c == '\0'
}

/// The address written through `col` of `text`, a row's characters, cell by cell.
pub fn in_text(text: &[char], col: usize) -> Option<String> {
    if col >= text.len() || breaks(text[col]) {
        return None;
    }
    let mut start = col;
    while start > 0 && !breaks(text[start - 1]) {
        start -= 1;
    }
    let mut end = col + 1;
    while end < text.len() && !breaks(text[end]) {
        end += 1;
    }
    let word: String = text[start..end].iter().collect();
    // From the scheme on: "(see https://x)" starts at the h.
    let (at, scheme) = SCHEMES.iter().filter_map(|s| word.find(s).map(|i| (i, *s))).min_by_key(|(i, _)| *i)?;
    if start + word[..at].chars().count() > col {
        return None;
    }
    let mut url = word[at..].to_owned();
    // A closing bracket is the address's when it has the opening one too.
    while let Some(last) = url.chars().last().filter(|c| TRAILING.contains(c)) {
        let opens = match last {
            ')' => '(',
            ']' => '[',
            _ => '\0',
        };
        if opens != '\0' && url.matches(opens).count() >= url.matches(last).count() {
            break;
        }
        url.pop();
    }
    (url.len() > scheme.len() && start + word[..at].chars().count() + url.chars().count() > col).then_some(url)
}

/// The link at cell (row, col) of the screen, OSC 8's first.
pub fn at(screen: &Screen, (row, col): (usize, usize)) -> Option<String> {
    let cols = screen.cols as usize;
    let cells = screen.cells.get(row * cols..(row + 1) * cols)?;
    if let Some(i) = cells.get(col)?.link {
        return screen.links.get(i as usize).cloned();
    }
    // Cells as characters: a wide one's spacer stays a cell so columns line up.
    let text: Vec<char> = cells.iter().map(|c| if c.flags & flags::WIDE_SPACER != 0 { '\0' } else { c.c }).collect();
    in_text(&text, col)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(line: &str, col: usize) -> Option<String> {
        in_text(&line.chars().collect::<Vec<_>>(), col)
    }

    #[test]
    fn addresses_in_text_without_the_sentence_round_them() {
        let line = "see https://example.com/a?b=1. (or http://x.org/wiki/A_(b)) end";
        assert_eq!(find(line, 6).as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(find(line, 4).as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(find(line, 29), None, "the full stop");
        assert_eq!(find(line, 40).as_deref(), Some("http://x.org/wiki/A_(b)"));
        assert_eq!(find(line, 32), None, "the bracket before it");
        assert_eq!(find(line, 0), None);
        assert_eq!(find("https://", 2), None, "a scheme alone");
        assert_eq!(find("mailto:me@example.com", 3).as_deref(), Some("mailto:me@example.com"));
    }
}
