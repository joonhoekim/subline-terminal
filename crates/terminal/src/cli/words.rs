//! Reading the options of a command ([`Options::read`]: any order, a repeat warned about and
//! skipped), and the options of `new -d`, `attach --beside` and `layout`, read before the
//! command is called.

use std::fmt::Display;

pub use subline_terminal_core::options::{Opt, Options};

/// The options of `spec` at the front of `words`, each one given again warned about on stderr.
pub fn options<'a>(words: &'a [&'a str], spec: &[Opt]) -> Option<Options<'a>> {
    let read = Options::read(words, spec)?;
    warn_repeated(&read.repeated);
    Some(read)
}

/// The warning that each of the options `repeated` was given again and is skipped.
pub fn warn_repeated(repeated: &[impl Display]) {
    for option in repeated {
        eprintln!("subline-terminal: {option} given again: the first is kept");
    }
}

fn named(word: &&str) -> bool {
    !word.starts_with('-')
}

/// What the words after `new -d` ask.
#[derive(Debug, Default, PartialEq)]
pub struct NewWords<'a> {
    pub parent: Option<&'a str>,
    /// The folder it starts in.
    pub cwd: Option<&'a str>,
    pub name: Option<&'a str>,
}

/// The words after `new -d`: `--parent NAME`, `--cwd FOLDER` and the session's name, in any
/// order.
pub fn new_words<'a>(words: &'a [&'a str]) -> Option<NewWords<'a>> {
    const SPEC: &[Opt] = &[Opt::value(&["--parent"]), Opt::value(&["--cwd"])];
    let (first, words) = match words {
        [name, rest @ ..] if named(name) => (Some(*name), rest),
        _ => (None, words),
    };
    let o = options(words, SPEC)?;
    let name = match (first, o.rest) {
        (name, []) => name,
        (None, [name]) if named(name) => Some(*name),
        _ => return None,
    };
    Some(NewWords { parent: o.value("--parent"), cwd: o.value("--cwd"), name })
}

/// What the words after `attach` ask when it shows a session beside.
#[derive(Debug, Default, PartialEq)]
pub struct BesideWords<'a> {
    pub focus: bool,
    pub of: Option<&'a str>,
    pub side: Option<&'a str>,
    pub size: Option<&'a str>,
    pub name: &'a str,
}

/// The words after `attach` when it shows a session beside: `--beside`, `--focus`,
/// `--of NAME`, `--side SIDE` and `--size SIZE` (only with a side) in any order, then the
/// session's name.
pub fn beside_words<'a>(words: &'a [&'a str]) -> Option<BesideWords<'a>> {
    const SPEC: &[Opt] = &[Opt::flag(&["--beside"]), Opt::flag(&["--focus"]), Opt::value(&["--of"]), Opt::value(&["--side"]), Opt::value(&["--size"])];
    let o = options(words, SPEC)?;
    let asked = BesideWords { focus: o.has("--focus"), of: o.value("--of"), side: o.value("--side"), size: o.value("--size"), name: "" };
    match o.rest {
        [name] if o.has("--beside") && named(name) && (asked.side.is_some() || asked.size.is_none()) => Some(BesideWords { name, ..asked }),
        _ => None,
    }
}

/// What the words after `layout` ask.
#[derive(Debug, Default, PartialEq)]
pub struct LayoutWords<'a> {
    pub arrange: bool,
    pub of: Option<&'a str>,
    pub json: bool,
}

/// The words after `layout`: `--arrange`, `--of NAME` and `--json`, in any order.
pub fn layout_words<'a>(words: &'a [&'a str]) -> Option<LayoutWords<'a>> {
    let o = options(words, &[Opt::flag(&["--arrange"]), Opt::value(&["--of"]), Opt::flag(&["--json"])])?;
    o.rest.is_empty().then(|| LayoutWords { arrange: o.has("--arrange"), of: o.value("--of"), json: o.has("--json") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_d_and_attach_beside_take_their_options_in_any_order() {
        assert_eq!(new_words(&[]), Some(NewWords::default()));
        assert_eq!(new_words(&["s"]), Some(NewWords { name: Some("s"), ..Default::default() }));
        assert_eq!(new_words(&["--parent", "p"]), Some(NewWords { parent: Some("p"), ..Default::default() }));
        assert_eq!(new_words(&["--parent", "p", "s"]), Some(NewWords { parent: Some("p"), name: Some("s"), ..Default::default() }));
        assert_eq!(new_words(&["s", "--parent", "p"]), Some(NewWords { parent: Some("p"), name: Some("s"), ..Default::default() }));
        assert_eq!(new_words(&["--parent"]), None, "no session named --parent");
        assert_eq!(new_words(&["--cwd", "/a b", "s"]), Some(NewWords { cwd: Some("/a b"), name: Some("s"), ..Default::default() }));
        assert_eq!(new_words(&["--parent", "p", "--x"]), None);
        assert_eq!(beside_words(&["--beside", "w"]), Some(BesideWords { name: "w", ..Default::default() }));
        let all = BesideWords { focus: true, of: Some("ws"), side: Some("left"), size: Some("40c"), name: "w" };
        assert_eq!(beside_words(&["--size", "40c", "--focus", "--of", "ws", "--beside", "--side", "left", "w"]), Some(all));
        assert_eq!(beside_words(&["--beside", "--size", "40c", "w"]), None, "no side");
        assert_eq!(beside_words(&["--beside", "--of", "ws"]), None, "no name");
        assert_eq!(beside_words(&["--of", "ws", "w"]), None, "not beside");
        assert_eq!(beside_words(&["--beside", "w", "x"]), None);
        assert_eq!(layout_words(&[]), Some(LayoutWords::default()));
        assert_eq!(layout_words(&["--json", "--of", "ws"]), Some(LayoutWords { of: Some("ws"), json: true, ..Default::default() }));
        assert_eq!(layout_words(&["--of", "ws", "--arrange"]), Some(LayoutWords { arrange: true, of: Some("ws"), json: false }));
        assert_eq!(layout_words(&["--of"]), None);
        assert_eq!(layout_words(&["ws"]), None);
    }

    #[test]
    fn an_option_given_again_is_skipped_and_the_first_kept() {
        assert_eq!(new_words(&["--parent", "p", "--parent", "q", "s"]), Some(NewWords { parent: Some("p"), name: Some("s"), ..Default::default() }));
        assert_eq!(new_words(&["s", "--parent", "p", "--parent", "q"]), Some(NewWords { parent: Some("p"), name: Some("s"), ..Default::default() }));
        let twice = BesideWords { focus: true, of: Some("a"), name: "w", ..Default::default() };
        assert_eq!(beside_words(&["--beside", "--of", "a", "--focus", "--beside", "--of", "b", "--focus", "w"]), Some(twice));
        assert_eq!(layout_words(&["--json", "--of", "a", "--json", "--of", "b"]), Some(LayoutWords { arrange: false, of: Some("a"), json: true }));
    }
}
