//! Links on a screen: hyperlinks the program marked (OSC 8), and addresses and file paths written
//! out in the text. The window and the workbench find them by the same rules.

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::{Cell, Screen, flags, is_image_path, local_image_url};

const SCHEMES: &[&str] = &["https://", "http://", "file://", "ftp://", "mailto:"];

/// The hyperlink a workbench writes on a cell of its own while Ctrl+click on a file path is its to
/// answer. It leads nowhere. A workbench of an earlier version does not write it.
pub const PATHS_TAKEN: &str = "slt-paths:";

/// Whether the program showing `screen` opens the file paths on it by itself.
pub fn paths_taken(screen: &Screen) -> bool {
    screen.links.iter().any(|target| target == PATHS_TAKEN)
}

/// What may end an address written in the text but is more likely the sentence's.
const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', '\'', '"', ')', ']', '}', '>'];

/// The lines and blocks a border or a bar is drawn with are none of an address.
fn breaks(c: char) -> bool {
    c.is_whitespace() || "<>\"'`|{}^\\".contains(c) || c == '\0' || ('\u{2500}'..='\u{259f}').contains(&c)
}

/// The address written through `col` of `text`, a row's characters, cell by cell. One cut short with
/// an ellipsis is none: what is left would open something else.
pub fn in_text(text: &[char], col: usize) -> Option<(String, Range<usize>)> {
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
    if url.contains('…') {
        return None;
    }
    let from = start + word[..at].chars().count();
    let to = from + url.chars().count();
    (url.len() > scheme.len() && to > col).then_some((url, from..to))
}

/// A link on the screen: an address, or a file's full path with the line and column written
/// after it, and the cells it is written on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Link {
    pub target: String,
    pub place: Option<Place>,
    /// The program marked it (OSC 8): the words shown may be others than the target.
    pub marked: bool,
    /// On another machine's screen, what the path written may be: which is there is not known
    /// here. The target is the likeliest.
    pub tries: Vec<Try>,
    pub cells: Vec<(usize, usize)>,
}

/// A line, and a column when one is given, both from 1.
pub type Place = (u32, Option<u32>);

/// A path as it may have been written, and the place after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Try {
    pub path: String,
    pub place: Option<Place>,
}

/// Where paths written in the text are looked for: `~/` in `home`, others in each of `bases`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Ground {
    /// The text is another machine's: what looks like a path is taken for one.
    pub away: bool,
    pub home: Option<PathBuf>,
    pub bases: Vec<PathBuf>,
    /// Paths with spaces in them too: between quotes, or over a few words with one space between.
    pub spaced: bool,
}

/// Rows the terminal wrapped are read as one line this far up and down.
const JOINED: usize = 16;

/// A line as it was written: the rows it was wrapped over joined, a wide character one
/// character, each with its cell.
struct Line {
    chars: Vec<char>,
    cells: Vec<(usize, usize)>,
    /// It goes on below what was read: past the screen's last row, or too far.
    cut: bool,
}

fn line_through(screen: &Screen, row: usize) -> Option<Line> {
    let cols = screen.cols as usize;
    let rows = screen.cells.len().checked_div(cols)?;
    let goes_on = |r: usize| screen.cells[(r + 1) * cols - 1].flags & flags::WRAPPED != 0;
    if row >= rows {
        return None;
    }
    let (mut first, mut last) = (row, row);
    while first > 0 && row - first < JOINED && goes_on(first - 1) {
        first -= 1;
    }
    while last + 1 < rows && last - row < JOINED && goes_on(last) {
        last += 1;
    }
    let mut line = Line { chars: Vec::new(), cells: Vec::new(), cut: goes_on(last) };
    for r in first..=last {
        for (c, cell) in screen.cells[r * cols..(r + 1) * cols].iter().enumerate().filter(|(_, cell)| cell.flags & flags::WIDE_SPACER == 0) {
            line.chars.push(if cell.c == '\0' { ' ' } else { cell.c });
            line.cells.push((r, c));
        }
    }
    Some(line)
}

/// The pairs a path may be written between; the innermost round the place looked at is tried
/// first, then those round it, then the word whole (`app/[id]/page.tsx` has a pair of its own).
const PAIRS: &[(char, char)] = &[('`', '`'), ('"', '"'), ('\'', '\''), ('(', ')'), ('[', ']'), ('<', '>'), ('{', '}')];

/// The line and column written after a path: `a.rs:12:5`, `a.rs:12`, `a.ts(12,5)`, `a.md#L12`.
fn placed(word: &str) -> (&str, Option<Place>) {
    let number = |s: &str| s.parse::<u32>().ok().filter(|n| *n > 0 && s.bytes().all(|b| b.is_ascii_digit()));
    if let Some((path, inside)) = word.strip_suffix(')').and_then(|w| w.rsplit_once('(')) {
        let (line, col) = inside.split_once(',').map_or((inside, None), |(l, c)| (l, Some(c.trim())));
        if let Some(line) = number(line).filter(|_| col.is_none_or(|c| number(c).is_some())) {
            return (path, Some((line, col.and_then(number))));
        }
    }
    if let Some((path, line)) = word.rsplit_once("#L").and_then(|(p, l)| Some((p, number(l)?))) {
        return (path, Some((line, None)));
    }
    let mut parts = word.rsplitn(3, ':');
    match (parts.next().and_then(number), parts.next(), parts.next()) {
        (Some(col), Some(line), Some(path)) if number(line).is_some() => (path, number(line).map(|l| (l, Some(col)))),
        (Some(line), Some(_), _) => (&word[..word.rfind(':').unwrap_or(word.len())], Some((line, None))),
        _ => (word, None),
    }
}

/// Python's `File "app.py", line 12`: the line told after the closing quote.
fn line_after(rest: &[char]) -> Option<Place> {
    let rest: String = rest.iter().take(24).collect();
    let digits = rest.strip_prefix("\", line ").or_else(|| rest.strip_prefix("', line "))?;
    let line: String = digits.chars().take_while(char::is_ascii_digit).collect();
    line.parse().ok().filter(|n| *n > 0).map(|n| (n, None))
}

/// The file or folder `path` names on `ground`, when there is one. A word without `/` or `.`
/// is not looked for: every word of the text would be.
fn found(path: &str, ground: &Ground, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    if !path.contains(['/', '\\', '.']) || !path.chars().any(char::is_alphanumeric) || path.contains("://") {
        return None;
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return ground.home.as_ref().map(|home| home.join(rest)).filter(|p| exists(p));
    }
    if Path::new(path).is_absolute() {
        return Some(PathBuf::from(path)).filter(|p| exists(p));
    }
    ground.bases.iter().map(|base| base.join(path)).find(|p| exists(p))
}

/// The path written through `at` of `text`, a line's characters: the file it names on `ground`,
/// the place after it, and the characters it takes. What follows a path that is not of it (a
/// full stop, `에서는` after it in a sentence) is found by looking for the file without it:
/// characters outside ASCII and punctuation are let go from the end one by one, ASCII letters
/// and digits never (`main.rs` missing is not `main.r`).
pub fn path_in(text: &[char], at: usize, ground: &Ground, exists: &dyn Fn(&Path) -> bool) -> Option<(PathBuf, Option<Place>, Range<usize>)> {
    written(text, at, |path, place, span| found(path, ground, exists).map(|file| (file, place, span)))
}

/// The paths that may be written through `at` of `text`, in the order `path_in` looks for them,
/// with the likeliest one's place among them and its characters.
fn paths_in(text: &[char], at: usize) -> Option<(Vec<Try>, usize, Range<usize>)> {
    let mut tries: Vec<(Try, Range<usize>)> = Vec::new();
    let _ = written(text, at, |path, place, span| {
        if tries.len() < MOST_TRIES && like_a_path(path) {
            tries.push((Try { path: path.to_owned(), place }, span));
        }
        None::<()>
    });
    let ends = |t: &Try, last: fn(char) -> bool| t.path.chars().last().is_some_and(last);
    let likeliest = tries
        .iter()
        .position(|(t, _)| t.place.is_some() || (kind_of(&t.path).is_some() && ends(t, |c| c.is_ascii_alphanumeric())))
        .or_else(|| tries.iter().position(|(t, _)| ends(t, |c| !TRAILING.contains(&c))))
        .unwrap_or(0);
    let span = tries.get(likeliest)?.1.clone();
    Some((tries.into_iter().map(|(t, _)| t).collect(), likeliest, span))
}

/// The most paths one place of the text is taken for, and the longest.
const MOST_TRIES: usize = 64;
const LONGEST: usize = 4096;

/// Whether `word`, on another machine's screen, may be a path: it has a folder, or a name with
/// a kind after it.
fn like_a_path(word: &str) -> bool {
    word.len() <= LONGEST
        && !word.contains("://")
        && !word.chars().any(char::is_control)
        && word.chars().any(char::is_alphanumeric)
        && (word.contains('/') || word.contains('\\') || kind_of(word).is_some())
}

/// What follows the last dot of a file's name, when it is like a kind: a number is not.
fn kind_of(path: &str) -> Option<&str> {
    let (stem, kind) = path.rsplit(['/', '\\']).next()?.rsplit_once('.')?;
    let like = (1..=10).contains(&kind.len()) && kind.bytes().all(|b| b.is_ascii_alphanumeric()) && kind.bytes().any(|b| b.is_ascii_alphabetic());
    (like && (stem.is_empty() || stem.chars().any(char::is_alphanumeric))).then_some(kind)
}

/// The link to a file written through `at` of `line`, and its characters.
fn file_link(line: &Line, at: usize, ground: &Ground, exists: &dyn Fn(&Path) -> bool) -> Option<(Link, Range<usize>)> {
    if ground.away {
        let (tries, likeliest, span) = paths_in(&line.chars, at)?;
        let Try { path: target, place } = tries[likeliest].clone();
        return Some((Link { target, place, cells: line.cells[span.clone()].to_vec(), marked: false, tries }, span));
    }
    let text = &line.chars;
    let quoted = if ground.spaced { quoted_in(text, at, ground, exists) } else { None };
    let words = || if ground.spaced { words_in(text, at, ground, exists) } else { None };
    let (file, place, span) = quoted.or_else(|| path_in(text, at, ground, exists)).or_else(words)?;
    Some((Link { target: file.to_string_lossy().into_owned(), place, cells: line.cells[span.clone()].to_vec(), ..Link::default() }, span))
}

/// What `look` gives for the first word through `at` of `text` it takes for a path: each is
/// told without the place after it, with that place and the characters of both.
fn written<T>(text: &[char], at: usize, mut look: impl FnMut(&str, Option<Place>, Range<usize>) -> Option<T>) -> Option<T> {
    if at >= text.len() || text[at].is_whitespace() {
        return None;
    }
    let (mut start, mut end) = (at, at + 1);
    while start > 0 && !text[start - 1].is_whitespace() {
        start -= 1;
    }
    while end < text.len() && !text[end].is_whitespace() {
        end += 1;
    }
    let mut spans = vec![(start, end)];
    while let Some(&(from, to)) = spans.last() {
        let inner = PAIRS
            .iter()
            .filter_map(|&(open, close)| Some(((from..at).rev().find(|&i| text[i] == open)? + 1, (at + 1..to).find(|&i| text[i] == close)?)))
            .max_by_key(|(open, _)| *open);
        match inner {
            Some(inner) => spans.push(inner),
            None => break,
        }
    }
    spans.into_iter().rev().find_map(|(mut from, to)| {
        while from < at && PAIRS.iter().any(|(open, _)| *open == text[from]) {
            from += 1;
        }
        trimmed(text, from..to, at, &mut look)
    })
}

/// What `look` gives for `text[span]`, let go of from its end as [`path_in`] says, never past `at`.
fn trimmed<T>(text: &[char], span: Range<usize>, at: usize, look: &mut impl FnMut(&str, Option<Place>, Range<usize>) -> Option<T>) -> Option<T> {
    let (from, mut to) = (span.start, span.end);
    while to > at {
        let word: String = text[from..to].iter().collect();
        let (path, place) = placed(&word);
        if let Some(found) = look(path, place.or_else(|| line_after(&text[to..])), from..to) {
            return Some(found);
        }
        if text[to - 1].is_ascii_alphanumeric() {
            return None;
        }
        to -= 1;
    }
    None
}

/// The longest line, in characters, whose quotes are looked at for a path with spaces.
const QUOTED: usize = 4096;

/// How many words more a path with spaces is looked for on each side of the one at the place.
const WORDS: usize = 4;

/// A path with spaces between the quotes round `at`: `"my notes/a b.md"`, and the place written
/// inside them or right after them (`"a b.md":12`).
fn quoted_in(text: &[char], at: usize, ground: &Ground, exists: &dyn Fn(&Path) -> bool) -> Option<(PathBuf, Option<Place>, Range<usize>)> {
    if text.len() > QUOTED {
        return None;
    }
    ['`', '"', '\''].into_iter().find_map(|quote| {
        // Quotes pair up from the line's start, so what is between two quoted names is neither.
        let marks: Vec<usize> = (0..text.len()).filter(|&i| text[i] == quote).collect();
        let pair = marks.as_chunks::<2>().0.iter().find(|[from, to]| (from + 1..*to).contains(&at))?;
        let span = pair[0] + 1..pair[1];
        if !text[span.clone()].contains(&' ') {
            return None;
        }
        let word: String = text[span.clone()].iter().collect();
        let (path, place) = placed(&word);
        let file = found(path, ground, exists)?;
        let after = || {
            let rest: String = text[span.end + 1..].iter().take(24).take_while(|c| **c == ':' || c.is_ascii_digit()).collect();
            placed(&format!("_{}", rest.trim_end_matches(':'))).1
        };
        Some((file, place.or_else(after).or_else(|| line_after(&text[span.end..])), span))
    })
}

/// A path with spaces and no quotes: the word at `at` with a few of its neighbours, as few as
/// name a file.
fn words_in(text: &[char], at: usize, ground: &Ground, exists: &dyn Fn(&Path) -> bool) -> Option<(PathBuf, Option<Place>, Range<usize>)> {
    if text.get(at)?.is_whitespace() {
        return None;
    }
    let start = |from: usize| (0..from).rev().find(|&i| text[i].is_whitespace()).map_or(0, |i| i + 1);
    let end = |from: usize| (from..text.len()).find(|&i| text[i].is_whitespace()).unwrap_or(text.len());
    let (mut starts, mut ends) = (vec![start(at)], vec![end(at)]);
    while let Some(&from) = starts.last().filter(|&&from| starts.len() <= WORDS && from >= 2 && text[from - 1] == ' ' && !text[from - 2].is_whitespace()) {
        starts.push(start(from - 1));
    }
    while let Some(&to) = ends.last().filter(|&&to| ends.len() <= WORDS && to + 1 < text.len() && text[to] == ' ' && !text[to + 1].is_whitespace()) {
        ends.push(end(to + 1));
    }
    (1..=starts.len() + ends.len() - 2).find_map(|more| {
        (0..=more).find_map(|before| {
            let (from, to) = (*starts.get(before)?, *ends.get(more - before)?);
            trimmed(text, from..to, at, &mut |path, place, span| found(path, ground, exists).map(|file| (file, place, span)))
        })
    })
}

/// The link at cell (row, col) of the screen: OSC 8's first, then an address written in the
/// text, then a path that names a file on `ground`.
pub fn at(screen: &Screen, (row, col): (usize, usize), ground: &Ground, exists: &dyn Fn(&Path) -> bool) -> Option<Link> {
    let cols = screen.cols as usize;
    let cells = screen.cells.get(row * cols..(row + 1) * cols)?;
    if let Some(i) = cells.get(col)?.link {
        let on = (0..cols).filter(|&c| cells[c].link == Some(i)).map(|c| (row, c)).collect();
        return screen.links.get(i as usize).filter(|target| *target != PATHS_TAKEN).map(|target| Link {
            target: target.clone(),
            cells: on,
            marked: true,
            ..Link::default()
        });
    }
    let line = line_through(screen, row)?;
    // A wide character's second cell is its first.
    let at = line
        .cells
        .iter()
        .position(|&cell| cell == (row, col))
        .or_else(|| line.cells.iter().position(|&cell| Some(cell) == col.checked_sub(1).map(|c| (row, c))))?;
    if let Some((target, span)) = in_text(&line.chars, at) {
        // One whose end is not there would open something else.
        let whole = !line.cut || span.end < line.chars.len();
        return whole.then(|| Link { target, cells: line.cells[span].to_vec(), ..Link::default() });
    }
    file_link(&line, at, ground, exists).map(|(link, _)| link)
}

/// An address that reaches the right edge of a terminal shown inside another, and its cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeAddress {
    /// None when its end is not on the screen.
    pub target: Option<String>,
    pub cells: Vec<(usize, usize)>,
}

/// The addresses of `screen` that a terminal inside another shows up to its right edge, `cols`
/// cells wide. The outer terminal reads rows only, so it would open the part on one, with the
/// border beside it.
pub fn at_edge(screen: &Screen, cols: usize) -> Vec<EdgeAddress> {
    let wide = screen.cols as usize;
    let Some(edge) = cols.min(wide).checked_sub(1) else { return Vec::new() };
    let mut out: Vec<EdgeAddress> = Vec::new();
    let mut lines: Option<(usize, Line)> = None;
    for row in 0..screen.cells.len() / wide {
        let cell = &screen.cells[row * wide + edge];
        if cell.link.is_some() || out.last().is_some_and(|a| a.cells.contains(&(row, edge))) {
            continue;
        }
        // The rows of one line are read once.
        if lines.as_ref().is_none_or(|(last, _)| row > *last) {
            let Some(line) = line_through(screen, row) else { continue };
            lines = Some((line.cells.last().map_or(row, |c| c.0), line));
        }
        let Some((_, line)) = &lines else { continue };
        // The row's last character at the edge: a wide one that did not fit leaves its cell empty.
        let Some(at) = line.cells.iter().rposition(|&(r, c)| r == row && c <= edge) else { continue };
        let Some((target, span)) = in_text(&line.chars, at) else { continue };
        let whole = !line.cut || span.end < line.chars.len();
        out.push(EdgeAddress { target: whole.then_some(target), cells: line.cells[span].to_vec() });
    }
    out
}

/// What names the server of an `http:` or `https:` address, and where it is in the address. A
/// browser ends it at a `\\` too.
fn authority(url: &str) -> Option<(&str, Range<usize>, u16)> {
    let lower = url.get(..8.min(url.len()))?.to_ascii_lowercase();
    let (from, usual) = if lower.starts_with("https://") { (8, 443) } else { lower.starts_with("http://").then_some((7, 80))? };
    let rest = &url[from..];
    let to = from + rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    Some((&url[from..to], from..to, usual))
}

/// The port of the machine a program of which wrote `url`, when it is an address of that
/// machine's loopback (or of every address, as servers say where they listen).
pub fn loopback_port(url: &str) -> Option<u16> {
    let (authority, _, usual) = authority(url)?;
    let (host, port) = match authority.strip_prefix('[') {
        Some(rest) => rest.split_once(']').map(|(host, port)| (host, port.strip_prefix(':').unwrap_or(port)))?,
        None => authority.split_once(':').unwrap_or((authority, "")),
    };
    let host = host.to_ascii_lowercase();
    let loopback = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback() || ip.is_unspecified(),
        Err(_) => {
            host == "localhost" || host.strip_suffix(".localhost").is_some_and(|name| name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)))
        }
    };
    if !loopback {
        return None;
    }
    if port.is_empty() { Some(usual) } else { port.parse().ok().filter(|p| *p > 0) }
}

/// `url`, one of [`loopback_port`]'s, at port `local` of this machine: a name stays, an address
/// becomes the one that is listened on here.
pub fn on_port(url: &str, local: u16) -> String {
    let Some((authority, span, _)) = authority(url) else { return url.to_owned() };
    let name = authority.split(':').next().filter(|n| n.to_ascii_lowercase().ends_with("localhost")).unwrap_or("127.0.0.1");
    format!("{}{name}:{local}{}", &url[..span.start], &url[span.end..])
}

/// One visible word, possibly a Markdown link. Never infer a relative path or take
/// the path part of a web URL for a file on this machine.
fn written_image(word: &[Cell]) -> Option<(PathBuf, usize)> {
    let end = word.iter().rposition(|c| !TRAILING.contains(&c.c) || c.c == '?')?;
    let cells = &word[..=end];
    if cells.len() > 4096
        || !cells.iter().any(|c| matches!(c.c, '.' | '%'))
        || !cells.iter().any(|c| matches!(c.c, '/' | '\\'))
        || word.iter().any(|c| c.flags & flags::HIDDEN != 0)
    {
        return None;
    }
    let mut text = String::new();
    for cell in cells.iter().filter(|c| c.flags & flags::WIDE_SPACER == 0) {
        text.push(cell.c);
        text.extend(cell.extra.as_deref());
    }
    let token = text.trim_start_matches(|c| PAIRS.iter().any(|(open, _)| *open == c));
    let name = match token.rsplit_once("](") {
        Some((label, path)) if !label.contains("://") => path,
        _ => token,
    };
    let path = if name.starts_with("file://") {
        local_image_url(name)?
    } else {
        let path = Path::new(name);
        if !path.is_absolute() || !is_image_path(path) || name.chars().any(char::is_control) {
            return None;
        }
        if name.starts_with("//") || name.starts_with("\\\\") || name.contains(['?', '#']) {
            return None;
        }
        path.to_owned()
    };
    Some((path, end))
}

/// Up to four distinct visible image links, newest first, with the last cell of
/// each. A marked link's destination takes precedence over its displayed text.
pub fn image_links(screen: &Screen) -> Vec<(PathBuf, usize, usize)> {
    let cols = screen.cols as usize;
    let first = screen.above as usize * cols;
    let mut end = screen.cells.len().min(screen.rows as usize * cols);
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    while end > first && out.len() < 4 {
        let last = end - 1;
        let cell = &screen.cells[last];
        end = last;
        if cell.c.is_whitespace() || cell.c == '\0' {
            continue;
        }
        let (path, at) = if let Some(i) = cell.link {
            if cell.flags & flags::HIDDEN != 0 || !seen.insert(i) {
                continue;
            }
            let Some(path) = screen.links.get(i as usize).and_then(|s| local_image_url(s)) else { continue };
            (path, last)
        } else {
            let joined = |at: usize| {
                if at == 0 {
                    return false;
                }
                let prev = &screen.cells[at - 1];
                (!at.is_multiple_of(cols) || prev.flags & flags::WRAPPED != 0)
                    && (prev.flags & flags::WIDE_SPACER != 0 || (!prev.c.is_whitespace() && prev.c != '\0'))
            };
            while end > first && joined(end) && screen.cells[end - 1].link.is_none() {
                end -= 1;
            }
            if joined(end) {
                continue;
            }
            let Some((path, index)) = written_image(&screen.cells[end..=last]) else { continue };
            (path, end + index)
        };
        if !out.iter().any(|(p, _, _)| *p == path) {
            out.push((path, at / cols, at % cols));
        }
    }
    out
}

/// Something on the screen a key may pick: a link, or what looks like a git hash, copied.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    Link(Link),
    Hash(String, Vec<(usize, usize)>),
}

impl Spot {
    pub fn cells(&self) -> &[(usize, usize)] {
        match self {
            Spot::Link(link) => &link.cells,
            Spot::Hash(_, cells) => cells,
        }
    }
}

/// The git hash starting at `at` of `text`: 7 to 40 hex digits on their own, not all digits
/// nor all letters (a number, a word).
fn hash_at(text: &[char], at: usize) -> Option<Range<usize>> {
    if at > 0 && text[at - 1].is_alphanumeric() {
        return None;
    }
    let end = (at..text.len()).find(|&i| !text[i].is_alphanumeric()).unwrap_or(text.len());
    let word = &text[at..end];
    let hex = word.iter().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    (hex && (7..=40).contains(&word.len()) && word.iter().any(char::is_ascii_digit) && word.iter().any(char::is_ascii_alphabetic)).then_some(at..end)
}

/// Every spot of the screen, from the top: links the program marked, addresses, paths that
/// name a file on `ground`, hashes.
pub fn spots(screen: &Screen, ground: &Ground, exists: &dyn Fn(&Path) -> bool) -> Vec<Spot> {
    let cols = screen.cols as usize;
    let rows = screen.cells.len().checked_div(cols).unwrap_or(0);
    let mut out = Vec::new();
    let mut read_to = 0;
    for row in 0..rows {
        let cells = &screen.cells[row * cols..(row + 1) * cols];
        let mut col = 0;
        while col < cols {
            let Some(i) = cells[col].link else {
                col += 1;
                continue;
            };
            let end = (col..cols).find(|&c| cells[c].link != Some(i)).unwrap_or(cols);
            if let Some(target) = screen.links.get(i as usize).filter(|target| *target != PATHS_TAKEN) {
                out.push(Spot::Link(Link { target: target.clone(), cells: (col..end).map(|c| (row, c)).collect(), marked: true, ..Link::default() }));
            }
            col = end;
        }
        if row < read_to {
            continue;
        }
        let Some(line) = line_through(screen, row) else { continue };
        read_to = line.cells.last().map_or(row, |cell| cell.0) + 1;
        let marked = |at: usize| screen.cells[line.cells[at].0 * cols + line.cells[at].1].link.is_some();
        let mut at = 0;
        while at < line.chars.len() {
            if line.chars[at].is_whitespace() || marked(at) {
                at += 1;
                continue;
            }
            let address = in_text(&line.chars, at);
            if let Some((_, span)) = address.as_ref().filter(|(_, span)| line.cut && span.end == line.chars.len()) {
                at = span.end;
                continue;
            }
            let found = address
                .map(|(target, span)| (Spot::Link(Link { target, cells: line.cells[span.clone()].to_vec(), ..Link::default() }), span))
                .or_else(|| file_link(&line, at, ground, exists).map(|(link, span)| (Spot::Link(link), span)))
                .or_else(|| {
                    hash_at(&line.chars, at).map(|span| (Spot::Hash(line.chars[span.clone()].iter().collect(), line.cells[span.clone()].to_vec()), span))
                });
            match found {
                Some((spot, span)) => {
                    out.push(spot);
                    at = span.end.max(at + 1);
                }
                None => at += 1,
            }
        }
    }
    out.sort_by_key(|spot| spot.cells().first().copied());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Cursor, CursorShape, Modes};

    fn cell(c: char, flags: u16) -> Cell {
        Cell { c, extra: None, fg: Color::Foreground, bg: Color::Background, flags, underline: None, link: None }
    }

    fn screen(cols: u16, cells: Vec<Cell>) -> Screen {
        let cursor = Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: false, blinking: false };
        let rows = (cells.len() / cols as usize) as u16;
        Screen { cols, rows, cells, cursor, modes: Modes::default(), offset: 0, history: 0, above: 0, links: vec![], scrolled: 0, images: vec![] }
    }

    fn text_screen(text: &str) -> Screen {
        screen(text.chars().count() as u16, text.chars().map(|c| cell(c, 0)).collect())
    }

    #[test]
    fn a_picture_link_uses_its_real_destination_and_last_visible_cell() {
        let mut s = text_screen("/look.png notes");
        let url = if cfg!(windows) { "file:///C:/one.png" } else { "file:///one.png" };
        s.links = vec!["https://example.org/other.png".into(), url.into()];
        for cell in &mut s.cells[..9] {
            cell.link = Some(0);
        }
        for cell in &mut s.cells[10..] {
            cell.link = Some(1);
        }
        assert_eq!(image_links(&s), [(local_image_url(url).unwrap(), 0, 14)]);
        s.cells[10..].iter_mut().for_each(|cell| cell.flags |= flags::HIDDEN);
        assert!(image_links(&s).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn local_picture_paths_in_plain_and_markdown_text_are_deduplicated_from_the_end() {
        let s = text_screen("/old.png /a.TiF [a picture](/b.JPEG) ![c](/c.gif) /a.TiF, file:///a%20b.webp.");
        let names: Vec<_> = image_links(&s).into_iter().map(|(p, _, _)| p).collect();
        assert_eq!(names, ["/a b.webp", "/a.TiF", "/c.gif", "/b.JPEG"].map(PathBuf::from));
    }

    #[cfg(unix)]
    #[test]
    fn hidden_paths_and_links_without_a_visible_local_destination_are_ignored() {
        let mut s = text_screen("/h.png https://e/x.jpeg [label](file://e/x.tif) ../rel.gif //host/f.png /path.txt /x.png.txt /x.webp?foo");
        s.cells[1].flags |= flags::HIDDEN;
        assert!(image_links(&s).is_empty());
        let mut wrapped = text_screen("https://e/path.png");
        wrapped.cols = 9;
        wrapped.rows = 2;
        wrapped.above = 1;
        wrapped.cells[8].flags |= flags::WRAPPED;
        assert!(image_links(&wrapped).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn only_visible_rows_can_supply_a_wrapped_picture_path() {
        let mut s = text_screen("/old.png /really/long.png  ");
        s.cols = 9;
        s.rows = 3;
        s.above = 1;
        s.cells[17].flags |= flags::WRAPPED;
        assert_eq!(image_links(&s), [(PathBuf::from("/really/long.png"), 2, 6)]);
    }

    fn find(line: &str, col: usize) -> Option<String> {
        in_text(&line.chars().collect::<Vec<_>>(), col).map(|(url, _)| url)
    }

    #[test]
    fn an_address_of_the_loopback_is_told_from_one_that_only_looks_like_it() {
        for (url, port) in [
            ("http://localhost:5173/a?b", 5173),
            ("HTTP://LOCALHOST:80", 80),
            ("https://localhost/x", 443),
            ("http://app.localhost:3000", 3000),
            ("http://127.0.0.1:8000/", 8000),
            ("http://0.0.0.0:8000", 8000),
            ("http://[::1]:9/", 9),
            ("http://[::]:9", 9),
            ("http://localhost:1\\\\@evil.org", 1),
        ] {
            assert_eq!(loopback_port(&url.replace("\\\\", "\\")), Some(port), "{url}");
        }
        for url in [
            "http://localhost.evil.org:80",
            "http://localhost:80@evil.org/",
            "http://me@localhost:80/",
            "http://evil.org/localhost:80",
            "http://10.0.0.1:80",
            "http://localhost:0",
            "http://localhost:99999",
            "http://localhost:80x",
            "ftp://localhost:21",
            "http://a b.localhost:80",
            "http://한",
        ] {
            assert_eq!(loopback_port(url), None, "{url}");
        }
        assert_eq!(on_port("http://localhost:5173/a?b#c", 4000), "http://localhost:4000/a?b#c");
        assert_eq!(on_port("https://app.localhost", 4000), "https://app.localhost:4000");
        assert_eq!(on_port("http://0.0.0.0:8000/", 8000), "http://127.0.0.1:8000/");
        assert_eq!(on_port("http://[::1]:9", 1234), "http://127.0.0.1:1234");
    }

    #[test]
    fn on_another_machines_screen_what_looks_like_a_path_is_one_with_what_else_it_may_be() {
        let on = |line: &str, col: usize| {
            let text: Vec<char> = line.chars().collect();
            paths_in(&text, col).map(|(tries, i, span)| (tries[i].path.clone(), tries[i].place, text[span].iter().collect::<String>(), tries.len()))
        };
        let path = |line: &str| on(line, 2).map(|(path, place, ..)| (path, place));
        assert_eq!(path("src/main.rs:12:5: error"), Some(("src/main.rs".into(), Some((12, Some(5))))));
        assert_eq!(path("main.rs에서는 안 된다"), Some(("main.rs".into(), None)));
        assert_eq!(path("docs/한글.md를 본다"), Some(("docs/한글.md".into(), None)));
        assert_eq!(path("(src/a.rs)."), Some(("src/a.rs".into(), None)));
        assert_eq!(path("~/notes/todo"), Some(("~/notes/todo".into(), None)));
        assert_eq!(path("Makefile"), None);
        assert_eq!(path("1.25 and more"), None, "a number");
        assert_eq!(path("https://x.org/a.rs"), None);
        assert_eq!(on("app/[id]/page.tsx", 5).unwrap().0, "app/[id]/page.tsx", "`id` alone is no path");
        assert!(on("docs/한글.md를", 2).unwrap().3 > 1, "with the particle too");
        let long = "a/".repeat(5000);
        assert_eq!(path(&long), None);
    }

    #[cfg(unix)]
    const FILES: &[&str] = &[
        "/r/src/main.rs",
        "/r/apps/page.tsx",
        "/r/index.ts",
        "/r/app.py",
        "/r/app/[id]/page.tsx",
        "/r/README.md",
        "/r/docs",
        "/home/me/notes/todo.md",
        "/etc/hosts",
    ];

    #[cfg(unix)]
    fn ground() -> Ground {
        Ground { home: Some("/home/me".into()), bases: vec!["/r".into()], ..Ground::default() }
    }

    #[cfg(unix)]
    /// The path found at the first character of `on` in `line`.
    fn path(line: &str, on: &str) -> Option<(String, Option<Place>)> {
        let text: Vec<char> = line.chars().collect();
        let at = line[..line.find(on).unwrap()].chars().count();
        let exists = |p: &Path| FILES.contains(&p.to_str().unwrap().trim_end_matches('/'));
        path_in(&text, at, &ground(), &exists).map(|(file, place, _)| (file.to_string_lossy().into_owned(), place))
    }

    #[cfg(unix)]
    fn file(path: &str) -> Option<(String, Option<Place>)> {
        Some((path.into(), None))
    }

    #[cfg(unix)]
    #[test]
    fn a_path_in_the_text_is_a_link_when_the_file_is_there() {
        assert_eq!(path("  --> src/main.rs:12:5", "main"), Some(("/r/src/main.rs".into(), Some((12, Some(5))))));
        assert_eq!(path("src/main.rs:12: unused", "src"), Some(("/r/src/main.rs".into(), Some((12, None)))));
        assert_eq!(path("index.ts(12,5): error", "index"), Some(("/r/index.ts".into(), Some((12, Some(5))))));
        assert_eq!(path("see README.md#L3 first", "README"), Some(("/r/README.md".into(), Some((3, None)))));
        assert_eq!(path("  File \"app.py\", line 12, in <module>", "app"), Some(("/r/app.py".into(), Some((12, None)))));
        assert_eq!(path("in ~/notes/todo.md.", "notes"), file("/home/me/notes/todo.md"), "home, and the sentence's full stop");
        assert_eq!(path("cat /etc/hosts", "etc"), file("/etc/hosts"));
        assert_eq!(path("the docs/ folder", "docs"), file("/r/docs/"), "a folder too");
        assert_eq!(path("src/gone.rs:3", "gone"), None, "no such file");
        assert_eq!(path("df.info() and System.Net", "info"), None, "code is no file");
        assert_eq!(path("main is here", "main"), None, "a word without a slash or a dot is not looked for");
        assert_eq!(path("see https://example.com/src/main.rs", "src"), None, "an address is not a path");
    }

    #[cfg(unix)]
    #[test]
    fn what_a_sentence_puts_round_a_path_is_not_the_path() {
        assert_eq!(path("apps/page.tsx에 있다", "apps"), file("/r/apps/page.tsx"), "a particle after it");
        assert_eq!(path("apps/page.tsx에서는 그렇다", "page"), file("/r/apps/page.tsx"));
        assert_eq!(path("apps/page.tsx에 있다", "에"), None, "the particle itself is no link");
        assert_eq!(path("고친 곳은 `apps/page.tsx`에 있다", "apps"), file("/r/apps/page.tsx"), "in backticks");
        assert_eq!(path("(src/main.rs:12)를 보면", "src"), Some(("/r/src/main.rs".into(), Some((12, None)))));
        assert_eq!(path("\"src/main.rs\", 'index.ts'", "index"), file("/r/index.ts"));
        assert_eq!(path("app/[id]/page.tsx", "id"), file("/r/app/[id]/page.tsx"), "brackets of the path's own, from inside them");
        assert_eq!(path("app/[id]/page.tsx", "page"), file("/r/app/[id]/page.tsx"));
        assert_eq!(path("src/main.r", "src"), None, "letters are never let go to find a file");
    }

    #[test]
    fn an_address_ends_at_a_border_and_one_cut_short_is_none() {
        let read = |text: &str, col| in_text(&text.chars().collect::<Vec<_>>(), col).map(|(url, _)| url);
        for text in ["│https://a.org/b│next", "https://a.org/b┃", "━https://a.org/b▌"] {
            assert_eq!(read(text, 4).as_deref(), Some("https://a.org/b"), "{text}");
        }
        assert_eq!(read("│https://a.org/b│next", 17), None);
        assert_eq!(read("https://a.org/lon… 2 days", 4), None);
        assert_eq!(read("https://a.org/\u{ac00}", 4).as_deref(), Some("https://a.org/\u{ac00}"));
    }

    #[test]
    fn an_address_that_goes_on_below_the_screen_is_no_link() {
        let mut s = text_screen("https://a.org/bc");
        assert!(at(&s, (0, 3), &Ground::default(), &|_| false).is_some());
        s.cells.last_mut().unwrap().flags |= flags::WRAPPED;
        assert_eq!(at(&s, (0, 3), &Ground::default(), &|_| false), None);
        assert_eq!(spots(&s, &Ground::default(), &|_| false), []);
    }

    #[test]
    fn a_terminal_inside_another_tells_of_the_addresses_at_its_edge() {
        let row = |text: &str, wraps: bool| {
            let mut cells: Vec<Cell> = text.chars().map(|c| cell(c, 0)).collect();
            cells.resize(12, cell(' ', 0));
            cells[11].flags = if wraps { flags::WRAPPED } else { 0 };
            cells
        };
        let rows = [row("x http://a.b", true), row("cdefghijklmn", true), row("o. http://a", false), row("http://a.bcd", false), row("http://e.fgh", true)];
        let s = screen(12, rows.concat());
        let found = at_edge(&s, 12);
        assert_eq!(found.iter().map(|a| a.target.as_deref()).collect::<Vec<_>>(), [Some("http://a.bcdefghijklmno"), Some("http://a.bcd"), None]);
        assert_eq!((found[0].cells[0], *found[0].cells.last().unwrap()), ((0, 2), (2, 0)));
        assert_eq!((found[1].cells.len(), found[2].cells.len()), (12, 12), "one that ends at the border, and one that goes on below");
        // A narrower view cuts what the screen has on one row.
        assert_eq!(at_edge(&s, 11).len(), 4);
        assert_eq!((at_edge(&s, 0), at_edge(&s, 30).len()), (Vec::new(), 3));
    }

    #[test]
    fn a_workbenchs_mark_is_no_link() {
        let mut s = text_screen("x y");
        assert!(!paths_taken(&s));
        s.links = vec![PATHS_TAKEN.into()];
        s.cells[0].link = Some(0);
        assert!(paths_taken(&s));
        assert_eq!(at(&s, (0, 0), &Ground::default(), &|_| true), None);
        assert_eq!(spots(&s, &Ground::default(), &|_| false), []);
    }

    #[cfg(unix)]
    #[test]
    fn a_path_with_spaces_is_found_where_it_is_asked_for() {
        const SPACED: &[&str] = &["/r/my notes/a b.md", "/r/b.md", "/r/src/main.rs"];
        let look = |line: &str, on: &str, spaced: bool| {
            let col = line[..line.find(on).unwrap()].chars().count();
            let ground = Ground { spaced, ..ground() };
            let link = at(&text_screen(line), (0, col), &ground, &|p| SPACED.contains(&p.to_str().unwrap()))?;
            Some((link.target, link.place, link.cells.len()))
        };
        let file = |place, cells| Some(("/r/my notes/a b.md".to_owned(), place, cells));
        for on in ["my", "notes", "a b"] {
            assert_eq!(look("open 'my notes/a b.md' now", on, true), file(None, 15), "{on}");
            assert_eq!(look("  --> my notes/a b.md:12:5: unused", on, true), file(Some((12, Some(5))), 20), "{on}");
        }
        assert_eq!(look("'my notes/a b.md'", "b.md", true), file(None, 15), "quotes hold one name");
        assert_eq!(look("my notes/a b.md", "b.md", true).map(|l| l.0), Some("/r/b.md".into()), "as few words as name a file");
        assert_eq!(look("\"my notes/a b.md\":7", "notes", true), file(Some((7, None)), 15));
        assert_eq!(look("File \"my notes/a b.md\", line 3, in f", "notes", true), file(Some((3, None)), 15));
        assert_eq!(look("`x y` my notes/a b.md `z`", "my", true), file(None, 15), "between two quoted words");
        assert_eq!(look("in src/main.rs now", "main", true), Some(("/r/src/main.rs".into(), None, 11)));
        assert_eq!(look("my  notes/a b.md", "my", true), None, "two spaces part two columns");
        assert_eq!(look("'my notes/a b.md'", "notes", false), None);
        assert_eq!(look("'my notes/a b.md'", "b.md", false).map(|l| l.0), Some("/r/b.md".into()), "cut at spaces");
    }

    #[test]
    fn a_hash_is_hex_of_a_hashs_length_with_digits_and_letters() {
        let at = |line: &str, on: &str| {
            let text: Vec<char> = line.chars().collect();
            hash_at(&text, line[..line.find(on).unwrap()].chars().count()).map(|span| text[span].iter().collect::<String>())
        };
        assert_eq!(at("d3b1b4b docs: a survey", "d3b").as_deref(), Some("d3b1b4b"));
        assert_eq!(at("commit 63d823f0a1b2c3d4e5f60718293a4b5c6d7e8f90", "63d").map(|h| h.len()), Some(40));
        assert_eq!(at("1234567 and deadbeef", "123"), None, "a number");
        assert_eq!(at("1234567 and defaced", "def"), None, "a word");
        assert_eq!(at("d3b1b4b", "3b1"), None, "from its start only");
        assert_eq!(at("ab12 xd3b1b4b", "d3b"), None, "inside a word");
        assert_eq!(at("abc123", "abc"), None, "too short");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_wrapped_over_rows_is_one_and_a_wide_character_one_character() {
        let cols = 12;
        let row = |text: &str, wrapped: bool| {
            let mut row = Vec::new();
            for c in text.chars() {
                let wide = !c.is_ascii();
                row.push(cell(c, if wide { flags::WIDE } else { 0 }));
                if wide {
                    row.push(cell(' ', flags::WIDE_SPACER));
                }
            }
            row.resize(cols, cell(' ', 0));
            if wrapped {
                row[cols - 1].flags |= flags::WRAPPED;
            }
            row
        };
        let cells = [row("go https://e", true), row("xample.com/a", false), row("고침 src/mai", true), row("n.rs에 있다", false)].concat();
        let screen = screen(cols as u16, cells);
        let exists = |p: &Path| FILES.contains(&p.to_str().unwrap());
        let link = |cell| at(&screen, cell, &ground(), &exists);
        let url = link((1, 3)).unwrap();
        assert_eq!((url.target.as_str(), url.cells.first(), url.cells.len()), ("https://example.com/a", Some(&(0, 3)), 21));
        let file = link((2, 6)).unwrap();
        assert_eq!((file.target.as_str(), file.cells.first(), file.cells.last()), ("/r/src/main.rs", Some(&(2, 5)), Some(&(3, 3))));
        assert_eq!(link((3, 1)).map(|l| l.target), Some("/r/src/main.rs".into()), "from its second row");
        assert_eq!(link((3, 4)), None, "the particle");
        assert_eq!(link((2, 1)), None, "a wide character's second cell is no link either");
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
