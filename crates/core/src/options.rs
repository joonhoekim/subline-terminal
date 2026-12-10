//! The long options of a command line, read in any order: the reader every command of the
//! terminal and the window's `run` share.
//!
//! An option given again is not an error: the first is kept, the repeat (and its value) is
//! skipped and listed in [`Options::repeated`], for the caller to warn about. `--` ends the
//! options and is not kept; so does the first word that is not one of them.

/// What an option takes after it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Takes {
    Nothing,
    /// The next word, whatever it is.
    Value,
    /// The next word when there is one that does not begin with `-`.
    MaybeValue,
}

/// An option: its names (the first is the one it is asked by) and what it takes.
#[derive(Clone, Copy, Debug)]
pub struct Opt {
    names: &'static [&'static str],
    takes: Takes,
}

impl Opt {
    pub const fn flag(names: &'static [&'static str]) -> Self {
        Self { names, takes: Takes::Nothing }
    }

    pub const fn value(names: &'static [&'static str]) -> Self {
        Self { names, takes: Takes::Value }
    }

    pub const fn maybe_value(names: &'static [&'static str]) -> Self {
        Self { names, takes: Takes::MaybeValue }
    }
}

/// The options read from the front of a command line's words.
#[derive(Debug, PartialEq)]
pub struct Options<'a> {
    given: Vec<(&'static str, Option<&'a str>)>,
    /// The words of the options given again, as they were written, in order.
    pub repeated: Vec<&'a str>,
    /// The words after the options.
    pub rest: &'a [&'a str],
}

impl<'a> Options<'a> {
    /// The options of `spec` at the front of `words`; `None` when one that takes a value is the
    /// last word.
    pub fn read(mut words: &'a [&'a str], spec: &[Opt]) -> Option<Self> {
        let mut read = Self { given: Vec::new(), repeated: Vec::new(), rest: &[] };
        loop {
            match words {
                ["--", rest @ ..] => {
                    words = rest;
                    break;
                }
                [word, rest @ ..] => {
                    let Some(opt) = spec.iter().find(|o| o.names.contains(word)) else { break };
                    let (value, rest) = match (opt.takes, rest) {
                        (Takes::Nothing, _) => (None, rest),
                        (Takes::Value, [value, rest @ ..]) => (Some(*value), rest),
                        (Takes::Value, []) => return None,
                        (Takes::MaybeValue, [value, rest @ ..]) if !value.starts_with('-') => (Some(*value), rest),
                        (Takes::MaybeValue, _) => (None, rest),
                    };
                    match read.has(opt.names[0]) {
                        true => read.repeated.push(word),
                        false => read.given.push((opt.names[0], value)),
                    }
                    words = rest;
                }
                [] => break,
            }
        }
        read.rest = words;
        Some(read)
    }

    /// Whether option `name` (its first name) was given.
    pub fn has(&self, name: &str) -> bool {
        self.given.iter().any(|(n, _)| *n == name)
    }

    /// The value option `name` (its first name) was given.
    pub fn value(&self, name: &str) -> Option<&'a str> {
        self.given.iter().find(|(n, _)| *n == name).and_then(|(_, v)| *v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &[Opt] = &[Opt::flag(&["-d", "--detached"]), Opt::value(&["--name"]), Opt::maybe_value(&["--wait"])];

    #[test]
    fn options_come_in_any_order_and_end_at_a_word_of_another_kind_or_at_two_dashes() {
        let o = Options::read(&["--name", "w", "-d", "make", "-d"], SPEC).unwrap();
        assert!(o.has("-d"));
        assert_eq!(o.value("--name"), Some("w"));
        assert_eq!(o.rest, ["make", "-d"]);
        let o = Options::read(&["--detached", "--", "--name", "x"], SPEC).unwrap();
        assert!(o.has("-d") && !o.has("--name"));
        assert_eq!(o.rest, ["--name", "x"]);
        assert_eq!(Options::read(&["-d", "--name"], SPEC), None, "--name without its value");
    }

    #[test]
    fn an_option_given_again_keeps_the_first_and_is_listed() {
        let o = Options::read(&["--name", "a", "-d", "--name", "b", "--detached", "x"], SPEC).unwrap();
        assert_eq!(o.value("--name"), Some("a"));
        assert_eq!(o.repeated, ["--name", "--detached"]);
        assert_eq!(o.rest, ["x"], "the repeat's value is skipped with it");
    }

    #[test]
    fn a_value_that_may_be_left_out_is_a_word_without_a_dash() {
        let o = Options::read(&["--wait", "2s", "-d"], SPEC).unwrap();
        assert_eq!((o.value("--wait"), o.has("-d")), (Some("2s"), true));
        let o = Options::read(&["--wait", "-d"], SPEC).unwrap();
        assert_eq!((o.has("--wait"), o.value("--wait"), o.has("-d")), (true, None, true));
        let o = Options::read(&["--wait", "1s", "--wait", "2s"], SPEC).unwrap();
        assert_eq!((o.value("--wait"), o.rest.len(), o.repeated.len()), (Some("1s"), 0, 1));
    }
}
