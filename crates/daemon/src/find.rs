//! Finding in a session's lines: the words as they are, or a regular expression, held to a time
//! and a size as it is the user's to write and the daemon's sessions wait while it runs.

use std::time::{Duration, Instant};

use alacritty_terminal::Term;
use regex_automata::{meta::Regex, util::syntax};
use subline_terminal_proto::{FindBy, Found, Match, Unfound};

use crate::text::{self, Lines};

/// At most this many matches are told.
const MOST: usize = 10_000;
/// How long all the lines may take: the daemon serves nobody else meanwhile.
const TIME: Duration = Duration::from_millis(250);
/// The bytes a pattern's automaton takes at most: `[0-9a-f]{64}` and `\w{20}` fit, `\w{200}` does not.
const SIZE: usize = 2 << 20;
/// The characters of one line a pattern looks at: rows joined back may be far longer.
const LINE: usize = 20_000;
/// Bytes of the automaton times characters, at most, in one line: the time is looked at between
/// two lines, and at worst each character is held against every state.
const WORK: usize = 400 << 20;

/// What `query` is looked for as.
enum Search {
    Words {
        query: Vec<char>,
        fold: bool,
    },
    /// With the characters of one line it looks at.
    Pattern(Regex, usize),
}

fn folded(c: char, fold: bool) -> char {
    if fold { c.to_lowercase().next().unwrap_or(c) } else { c }
}

impl Search {
    fn of(query: &str, by: FindBy) -> Result<Self, String> {
        let fold = !by.case && !capital(query, by.regex);
        if !by.regex {
            return Ok(Self::Words { query: query.chars().map(|c| folded(c, fold)).collect(), fold });
        }
        let regex = Regex::builder()
            .syntax(syntax::Config::new().case_insensitive(fold).nest_limit(50))
            .configure(Regex::config().nfa_size_limit(Some(SIZE)).hybrid_cache_capacity(SIZE))
            .build(query)
            .map_err(|err| if err.size_limit().is_some() { "the pattern is too large".to_owned() } else { said(&err) })?;
        let longest = LINE.min(WORK / regex.memory_usage().max(1));
        Ok(Self::Pattern(regex, longest))
    }
}

/// Whether a capital was typed, which asks for the case as it is: of a pattern not one that is
/// part of a class (`\W`).
fn capital(query: &str, regex: bool) -> bool {
    let mut escaped = false;
    query.chars().any(|c| {
        let class = escaped;
        escaped = regex && !class && c == '\\';
        c.is_uppercase() && !class
    })
}

/// Why a pattern is none, in the words of its innermost cause, which has the drawing of the
/// pattern left out.
fn said(err: &dyn std::error::Error) -> String {
    let mut last = err;
    while let Some(cause) = last.source() {
        last = cause;
    }
    let text = last.to_string();
    let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
    line.strip_prefix("error: ").unwrap_or(line).chars().take(120).collect()
}

/// Where `query` is, the newest first.
pub(crate) fn find<T>(term: &Term<T>, query: &str, by: FindBy, lines: Lines) -> Found {
    find_within(term, query, by, lines, TIME)
}

fn find_within<T>(term: &Term<T>, query: &str, by: FindBy, lines: Lines, time: Duration) -> Found {
    if query.is_empty() {
        return Found::default();
    }
    let search = match Search::of(query, by) {
        Ok(search) => search,
        Err(why) => return Found { matches: Vec::new(), why: Some(Unfound::Pattern(why)) },
    };
    let until = Instant::now() + time;
    let mut matches: Vec<Match> = Vec::new();
    let mut whole = true;
    let units = text::units(term, lines);
    for (i, &unit) in units.iter().enumerate().rev() {
        if Instant::now() >= until {
            return Found { matches, why: Some(Unfound::TooLong) };
        }
        let line = units.len() - 1 - i;
        // The blank cells after the text are not the line's, and most cells of a history are
        // such: `$` is where the text ends. Words that end in a space may still mean them.
        let blanks = matches!(&search, Search::Words { query, .. } if query.last().is_some_and(|c| c.is_whitespace()));
        let (mut chars, cols) = text::written(term, unit, blanks);
        let mut push = |from: usize, to: usize| {
            matches.push(Match { line, col: cols[from], len: cols[to] - cols[from] });
            matches.len() < MOST
        };
        match &search {
            Search::Pattern(regex, longest) => {
                whole &= chars.len() <= *longest;
                chars.truncate(*longest);
                let text: String = chars.iter().collect();
                let (mut at, mut byte) = (0, 0);
                let mut chars_to = |to: usize| {
                    at += text[byte..to].chars().count();
                    byte = to;
                    at
                };
                for found in regex.find_iter(&text).filter(|m| !m.is_empty()) {
                    let (from, to) = (chars_to(found.start()), chars_to(found.end()));
                    if !push(from, to) {
                        return Found { matches, why: None };
                    }
                }
            }
            Search::Words { query, fold } => {
                chars.iter_mut().for_each(|c| *c = folded(*c, *fold));
                let mut at = 0;
                while at + query.len() <= chars.len() {
                    if chars[at..at + query.len()] != query[..] {
                        at += 1;
                        continue;
                    }
                    if !push(at, at + query.len()) {
                        return Found { matches, why: None };
                    }
                    at += query.len();
                }
            }
        }
    }
    Found { matches, why: (!whole).then_some(Unfound::TooLong) }
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::{
        event::VoidListener,
        term::{Config, test::TermSize},
        vte::ansi::{Processor, StdSyncHandler},
    };

    use super::*;

    fn term(cols: usize, rows: usize, text: &str) -> Term<VoidListener> {
        let mut term = Term::new(Config { scrolling_history: 20_000, ..Config::default() }, &TermSize::new(cols, rows), VoidListener);
        Processor::<StdSyncHandler>::new().advance(&mut term, text.as_bytes());
        term
    }

    fn at(found: &Found) -> Vec<(usize, u16, u16)> {
        found.matches.iter().map(|m| (m.line, m.col, m.len)).collect()
    }

    const WORDS: FindBy = FindBy { regex: false, case: false };
    const CASE: FindBy = FindBy { regex: false, case: true };
    const REGEX: FindBy = FindBy { regex: true, case: false };

    #[test]
    fn a_pattern_finds_in_each_line_and_words_are_no_pattern() {
        let t = term(30, 4, "error E0042 here\r\nE7 a.c\r\n한글 E0099\r\nabc");
        assert_eq!(at(&find(&t, r"E\d+", REGEX, Lines::Rows)), [(1, 5, 5), (2, 0, 2), (3, 6, 5)], "wide characters count as two");
        assert_eq!(at(&find(&t, "here$", REGEX, Lines::Rows)), [(3, 12, 4)], "the line ends where its text does");
        assert_eq!(at(&find(&t, "a.c", REGEX, Lines::Rows)), [(0, 0, 3), (2, 3, 3)]);
        assert_eq!(at(&find(&t, "a.c", WORDS, Lines::Rows)), [(2, 3, 3)]);
        assert_eq!(find(&t, "x*", REGEX, Lines::Rows), Found::default(), "matches of nothing are none");
    }

    #[test]
    fn a_pattern_may_ask_for_the_bounds_of_words_in_any_script() {
        let t = term(30, 4, "error errors\r\n\u{d55c}\u{ae00} error\r\n\u{d55c}\u{ae00}error");
        for lines in [Lines::Rows, Lines::Joined] {
            assert_eq!(at(&find(&t, r"\berror\b", REGEX, lines)), [(2, 5, 5), (3, 0, 5)]);
        }
        assert_eq!(at(&find(&t, r"\S+$", REGEX, Lines::Rows))[0], (1, 0, 9));
        let t = term(30, 2, "a \u{d55c}\u{ae00}");
        for by in [WORDS, REGEX] {
            assert_eq!(at(&find(&t, "\u{d55c}\u{ae00}", by, Lines::Rows)), [(1, 2, 4)], "a wide character that ends the line is whole");
        }
        assert_eq!(at(&find(&t, "\u{ae00} ", WORDS, Lines::Rows)), [(1, 4, 3)], "a blank typed after a word is one on the screen");
    }

    #[test]
    fn small_letters_match_either_case_unless_the_case_is_asked_for() {
        let t = term(20, 3, "Error error");
        for regex in [false, true] {
            let count = |query, case| find(&t, query, FindBy { regex, case }, Lines::Rows).matches.len();
            assert_eq!((count("error", false), count("Error", false), count("error", true)), (2, 1, 1), "regex: {regex}");
        }
        assert_eq!(find(&t, r"\Werror", REGEX, Lines::Rows).matches.len(), 1, "a class is no capital");
        assert_eq!(find(&t, r"error\W", REGEX, Lines::Rows).matches.len(), 1, "and the rest matches either case");
        assert_eq!(at(&find(&t, "Error", CASE, Lines::Rows)), [(2, 0, 5)]);
    }

    #[test]
    fn a_bad_pattern_says_why_and_a_huge_one_is_refused() {
        let t = term(20, 3, "text");
        let why = |query: &str| match find(&t, query, REGEX, Lines::Rows).why {
            Some(Unfound::Pattern(why)) => why,
            other => panic!("{query}: {other:?}"),
        };
        assert_eq!(why("(a"), "unclosed group");
        assert_eq!(why("[z-a]"), "invalid character class range, the start must be <= the end");
        assert_eq!(why(r"((\w{100}){100}){100}"), "the pattern is too large");
        for fits in [r"[0-9a-f]{64}", r"\w{20}"] {
            assert_eq!(find(&t, fits, REGEX, Lines::Rows), Found::default());
        }
        assert_eq!(find(&t, "(a", WORDS, Lines::Rows), Found::default(), "words are never bad");
    }

    /// Patterns that take exponential time where the engine goes back over the text.
    #[test]
    fn a_pattern_made_to_be_slow_ends_in_its_time() {
        let t = term(200, 24, &"a".repeat(200 * 500));
        for query in ["(a*)*b", "(a|a)*b", "(a|aa)+$b", r"(\w*a){12}b", r"(a{0,40}a){40}\bb", r"[^x]*a[^x]{400}b", ".*.*.*.*=.*"] {
            let started = Instant::now();
            for lines in [Lines::Rows, Lines::Joined] {
                find(&t, query, REGEX, lines);
            }
            assert!(started.elapsed() < Duration::from_secs(8), "{query}: {:?}", started.elapsed());
        }
        for by in [WORDS, REGEX] {
            assert_eq!(find_within(&t, "b", by, Lines::Rows, Duration::ZERO).why, Some(Unfound::TooLong), "said when not all was looked at");
        }
        assert_eq!(find(&t, "b", REGEX, Lines::Joined).why, Some(Unfound::TooLong), "a line longer than is looked at");
    }
}
