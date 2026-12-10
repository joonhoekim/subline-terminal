//! The options of `new -d`, `attach --beside` and `layout`, read before the command is called.

/// The words after `new -d`: `[--parent NAME] [NAME]`, in either order.
pub fn new_words<'a>(words: &[&'a str]) -> Option<(Option<&'a str>, Option<&'a str>)> {
    let named = |name: &&str| !name.starts_with('-');
    match words {
        [] => Some((None, None)),
        [name] if named(name) => Some((None, Some(name))),
        ["--parent", parent] => Some((Some(parent), None)),
        ["--parent", parent, name] | [name, "--parent", parent] if named(name) => Some((Some(parent), Some(name))),
        _ => None,
    }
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
pub fn beside_words<'a>(mut words: &[&'a str]) -> Option<BesideWords<'a>> {
    let (mut beside, mut asked) = (false, BesideWords::default());
    loop {
        match words {
            ["--beside", rest @ ..] if !beside => (beside, words) = (true, rest),
            ["--focus", rest @ ..] if !asked.focus => (asked.focus, words) = (true, rest),
            ["--of", given, rest @ ..] if asked.of.is_none() => (asked.of, words) = (Some(*given), rest),
            ["--side", given, rest @ ..] if asked.side.is_none() => (asked.side, words) = (Some(*given), rest),
            ["--size", given, rest @ ..] if asked.size.is_none() => (asked.size, words) = (Some(*given), rest),
            [name] if beside && !name.starts_with('-') && (asked.side.is_some() || asked.size.is_none()) => return Some(BesideWords { name, ..asked }),
            _ => return None,
        }
    }
}

/// The words after `layout`: `--of NAME` and `--json`, in either order.
pub fn layout_words<'a>(mut words: &[&'a str]) -> Option<(Option<&'a str>, bool)> {
    let (mut of, mut json) = (None, false);
    loop {
        match words {
            [] => return Some((of, json)),
            ["--of", given, rest @ ..] if of.is_none() => (of, words) = (Some(*given), rest),
            ["--json", rest @ ..] if !json => (json, words) = (true, rest),
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_d_and_attach_beside_take_their_options_in_any_order() {
        assert_eq!(new_words(&[]), Some((None, None)));
        assert_eq!(new_words(&["s"]), Some((None, Some("s"))));
        assert_eq!(new_words(&["--parent", "p"]), Some((Some("p"), None)));
        assert_eq!(new_words(&["--parent", "p", "s"]), Some((Some("p"), Some("s"))));
        assert_eq!(new_words(&["s", "--parent", "p"]), Some((Some("p"), Some("s"))));
        assert_eq!(new_words(&["--parent"]), None, "no session named --parent");
        assert_eq!(new_words(&["--parent", "p", "--x"]), None);
        assert_eq!(beside_words(&["--beside", "w"]), Some(BesideWords { name: "w", ..Default::default() }));
        let all = BesideWords { focus: true, of: Some("ws"), side: Some("left"), size: Some("40c"), name: "w" };
        assert_eq!(beside_words(&["--size", "40c", "--focus", "--of", "ws", "--beside", "--side", "left", "w"]), Some(all));
        assert_eq!(beside_words(&["--beside", "--size", "40c", "w"]), None, "no side");
        assert_eq!(beside_words(&["--beside", "--of", "ws"]), None, "no name");
        assert_eq!(beside_words(&["--of", "ws", "w"]), None, "not beside");
        assert_eq!(beside_words(&["--beside", "w", "x"]), None);
        assert_eq!(layout_words(&[]), Some((None, false)));
        assert_eq!(layout_words(&["--json", "--of", "ws"]), Some((Some("ws"), true)));
        assert_eq!(layout_words(&["--of"]), None);
        assert_eq!(layout_words(&["ws"]), None);
    }
}
