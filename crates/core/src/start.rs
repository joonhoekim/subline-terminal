//! What a window is opened on, and the words of the command line that say it: the ones typed
//! (`new NAME`, `run PROGRAM`), and the ones a window writes for the window that takes its place
//! or opens beside it.

use crate::{
    choice::choice,
    options::{Opt, Options},
    panes,
};

choice! {
    /// What a window opened with no word of what to show opens on (the settings' `start`).
    pub(crate) enum StartOn {
        /// The session used last that no other window shows; a new one when there is none.
        #[default]
        Recent = "recent",
        New = "new",
    }
}

#[derive(Debug, PartialEq)]
pub enum Start {
    /// As the settings' `start` says.
    Chosen,
    /// The session used last that no window shows, else a new one.
    Last,
    /// The newest layouts kept as windows closed, taken back from the daemon: one in this
    /// window, each other in a window of its own. With none kept, as `Last`.
    Recent,
    New(Option<String>),
    Attach(String),
    /// A new session running this program and its arguments, by this name if one is given.
    Run {
        name: Option<String>,
        command: Vec<String>,
    },
    /// Panes as a window had them before a hot restart, or as one opens them in another.
    Restore(panes::Restore),
}

impl Start {
    /// What a window is opened on, for the commands that open one.
    pub fn from_words(words: &[&str]) -> Option<Self> {
        Some(match words {
            [] => Self::Chosen,
            ["last"] => Self::Last,
            ["new"] => Self::New(None),
            ["new", name] if !is_detached(name) => Self::New(Some(name.to_string())),
            ["attach", name] if !name.starts_with("--") => Self::Attach(name.to_string()),
            ["run", rest @ ..] => match run_words(rest)? {
                RunWords { detached: false, beside: false, name, command, .. } => Self::Run { name, command },
                _ => return None,
            },
            ["restore", ..] => Self::Restore(panes::read_args(words)?),
            _ => return None,
        })
    }

    /// The words that open a window on this.
    pub fn words(&self) -> Vec<String> {
        match self {
            // Each the app's settings choose.
            Self::Chosen | Self::Recent => vec![],
            Self::Last => vec!["last".into()],
            Self::New(None) => vec!["new".into()],
            Self::New(Some(name)) => vec!["new".into(), name.clone()],
            Self::Attach(name) => vec!["attach".into(), name.clone()],
            Self::Run { name, command } => {
                let name = name.iter().flat_map(|name| ["--name".to_owned(), name.clone()]);
                ["run".to_owned()].into_iter().chain(name).chain(["--".to_owned()]).chain(command.iter().cloned()).collect()
            }
            Self::Restore(restore) => restore.words(),
        }
    }
}

fn is_detached(word: &str) -> bool {
    matches!(word, "-d" | "--detached")
}

/// What the words after `run` ask.
#[derive(Debug, PartialEq)]
pub struct RunWords {
    pub detached: bool,
    /// Shown beside the session it runs in, or beside session `of`, taking the keys when
    /// `focus`.
    pub beside: bool,
    pub focus: bool,
    pub of: Option<String>,
    /// The side of that session's pane to split for it (`--side`), and the new pane's share of
    /// it (`--size`, only with a side); beside only. The words as given
    /// ([`subline_terminal_proto::layout::Place::read`] reads them).
    pub side: Option<String>,
    pub size: Option<String>,
    /// Listed under this session; detached only.
    pub parent: Option<String>,
    pub name: Option<String>,
    /// The program and its arguments.
    pub command: Vec<String>,
    /// The options given again ([`Options::repeated`]).
    pub repeated: Vec<String>,
}

/// The words after `run` (`[-d [--parent NAME] | --beside [--focus] [--of NAME] [--side SIDE
/// [--size SIZE]]] [--name NAME] [--] PROGRAM [ARGS...]`, the options in any order).
pub fn run_words(words: &[&str]) -> Option<RunWords> {
    const SPEC: &[Opt] = &[
        Opt::flag(&["-d", "--detached"]),
        Opt::flag(&["--beside"]),
        Opt::flag(&["--focus"]),
        Opt::value(&["--name"]),
        Opt::value(&["--of"]),
        Opt::value(&["--parent"]),
        Opt::value(&["--side"]),
        Opt::value(&["--size"]),
    ];
    let o = Options::read(words, SPEC)?;
    let owned = |name| o.value(name).map(str::to_owned);
    let (detached, beside, focus) = (o.has("-d"), o.has("--beside"), o.has("--focus"));
    let (of, side, size, parent) = (owned("--of"), owned("--side"), owned("--size"), owned("--parent"));
    let fits = !o.rest.is_empty()
        && !(detached && beside)
        && (beside || (!focus && of.is_none() && side.is_none()))
        && (side.is_some() || size.is_none())
        && (detached || parent.is_none());
    let (name, command) = (owned("--name"), o.rest.iter().map(|w| w.to_string()).collect());
    let repeated = o.repeated.iter().map(|w| w.to_string()).collect();
    fits.then_some(RunWords { detached, beside, focus, of, side, size, parent, name, command, repeated })
}

#[cfg(test)]
mod tests {
    use subline_terminal_proto as proto;

    use super::*;

    fn run(name: Option<&str>, command: &[&str]) -> Start {
        Start::Run { name: name.map(str::to_owned), command: command.iter().map(|w| w.to_string()).collect() }
    }

    #[test]
    fn run_takes_a_name_and_the_detached_mark_in_any_order_before_the_program() {
        assert_eq!(Start::from_words(&["run", "make", "-d"]), Some(run(None, &["make", "-d"])));
        assert_eq!(Start::from_words(&["run", "--name", "build", "make"]), Some(run(Some("build"), &["make"])));
        assert_eq!(Start::from_words(&["run", "--name", "x", "--", "--name", "y"]), Some(run(Some("x"), &["--name", "y"])));
        assert_eq!(Start::from_words(&["run", "--name", "build"]), None, "no program");
        assert_eq!(Start::from_words(&["run", "--name", "build", "-d", "make"]), None, "detached: not a window's");
        let detached = |words: &[&str]| run_words(words).map(|w| (w.detached, w.name, w.command.join(" ")));
        assert_eq!(detached(&["-d", "--name", "w1", "claude", "--resume"]), Some((true, Some("w1".into()), "claude --resume".into())));
        assert_eq!(detached(&["--name", "w1", "--detached", "--", "-d"]), Some((true, Some("w1".into()), "-d".into())));
        assert_eq!(detached(&["-d", "-d", "x"]), Some((true, None, "x".into())), "the second -d is a repeat");
        let repeated = run_words(&["--name", "a", "-d", "--name", "b", "--", "x"]).unwrap();
        assert_eq!((repeated.name, repeated.repeated, repeated.command), (Some("a".into()), vec!["--name".to_owned()], vec!["x".to_owned()]));
    }

    #[test]
    fn run_beside_takes_focus_and_a_name_and_is_not_a_windows() {
        let words = |w: &[&str]| run_words(w);
        let beside = |focus, name: Option<&str>, command: &[&str]| RunWords {
            detached: false,
            beside: true,
            focus,
            of: None,
            side: None,
            size: None,
            parent: None,
            name: name.map(str::to_owned),
            command: command.iter().map(|w| w.to_string()).collect(),
            repeated: vec![],
        };
        assert_eq!(words(&["--beside", "--name", "w1", "--", "worker", "--focus"]), Some(beside(false, Some("w1"), &["worker", "--focus"])));
        assert_eq!(words(&["--focus", "--beside", "worker"]), Some(beside(true, None, &["worker"])));
        assert_eq!(words(&["--focus", "worker"]), None, "--focus only beside");
        assert_eq!(words(&["--beside", "-d", "worker"]), None, "beside or detached");
        assert_eq!(Start::from_words(&["run", "--beside", "worker"]), None, "not a window's");
    }

    #[test]
    fn run_beside_takes_a_side_and_a_size_only_with_it() {
        let place = |w: &[&str]| run_words(w).map(|w| (w.side, w.size, w.command.join(" ")));
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(place(&["--beside", "--size", "30%", "--side", "right", "pnpm", "dev"]), Some((some("right"), some("30%"), "pnpm dev".into())));
        assert_eq!(place(&["--side", "below", "--beside", "--", "x", "--size", "1r"]), Some((some("below"), None, "x --size 1r".into())));
        assert_eq!(place(&["--beside", "--size", "30%", "x"]), None, "--size only with --side");
        assert_eq!(place(&["--side", "right", "x"]), None, "--side only beside");
        assert_eq!(place(&["-d", "--side", "right", "x"]), None);
        assert_eq!(Start::from_words(&["run", "--side", "right", "x"]), None, "not a window's");
    }

    #[test]
    fn run_takes_the_session_beside_with_beside_and_the_parent_detached() {
        let of = |w: &[&str]| run_words(w).map(|w| (w.beside, w.of, w.command.join(" ")));
        assert_eq!(of(&["--of", "ws", "--beside", "--", "npm", "--of", "x"]), Some((true, Some("ws".into()), "npm --of x".into())));
        assert_eq!(of(&["--of", "ws", "npm"]), None, "--of only beside");
        assert_eq!(of(&["--of", "ws", "-d", "npm"]), None);
        let parent = |w: &[&str]| run_words(w).map(|w| (w.detached, w.parent, w.name));
        assert_eq!(parent(&["--parent", "ws", "-d", "--name", "t", "make"]), Some((true, Some("ws".into()), Some("t".into()))));
        assert_eq!(parent(&["--parent", "ws", "--beside", "make"]), None, "beside, the parent is the session beside");
        assert_eq!(Start::from_words(&["run", "--parent", "ws", "make"]), None, "--parent only detached");
        assert_eq!(Start::from_words(&["run", "--of", "ws", "make"]), None);
    }

    fn restore(shown: proto::SavedLayout, left: Vec<proto::SavedLayout>) -> panes::Restore {
        panes::Restore { shown: shown.into(), left: left.into_iter().map(Into::into).collect(), retile: false, follow: None }
    }

    #[test]
    fn restore_reads_the_panes_folded_and_the_session_followed() {
        let line = "restore master-stack row 2 500 pane a 500 pane fold focus 1 zoom fold 1 fold fold-new view bsp pane c fold 1 c retile follow view x";
        let words: Vec<&str> = line.split(' ').collect();
        let Some(start @ Start::Restore(read)) = &Start::from_words(&words) else { panic!("{line}") };
        assert_eq!((read.shown.folded.as_slice(), read.shown.fold_new), (["fold".to_owned()].as_slice(), true));
        assert_eq!((read.left[0].folded.as_slice(), read.left[0].fold_new), (["c".to_owned()].as_slice(), false));
        assert_eq!((read.retile, read.follow.clone().map(|f| (f.name, f.known))), (true, Some(("view".to_owned(), vec!["x".to_owned()]))));
        assert_eq!(start.words(), words, "written as read");
        for bad in ["restore bsp pane a fold 2 a", "restore bsp pane a fold", "restore bsp pane a follow"] {
            assert_eq!(Start::from_words(&bad.split(' ').collect::<Vec<_>>()), None, "{bad}");
        }
    }

    #[test]
    fn restore_opens_a_window_on_the_layout_written() {
        let saved = proto::SavedLayout { mode: panes::Mode::Bsp, root: proto::layout::SavedNode::Pane("--x".into()), focus: 0, zoom: false };
        let args = panes::write_args(&saved);
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(words, ["restore", "bsp", "pane", "--x"]);
        assert_eq!(Start::from_words(&words), Some(Start::Restore(restore(saved.clone(), vec![]))));
        assert_eq!(Start::from_words(&["restore", "bsp", "pane"]), None, "no name");
    }

    #[test]
    fn restore_reads_the_views_left_after_the_one_shown_and_a_session_named_view() {
        let pane = |name: &str| proto::layout::SavedNode::Pane(name.into());
        let shown = proto::SavedLayout { mode: panes::Mode::MasterStack, root: pane("view"), focus: 0, zoom: true };
        let split = proto::layout::SavedNode::Split { dir: panes::Dir::Row, children: vec![(500, pane("b")), (500, pane("view"))] };
        let left = vec![proto::SavedLayout { mode: panes::Mode::Bsp, root: split, focus: 1, zoom: false }, shown.clone()];
        let start = Start::Restore(restore(shown.clone(), left.clone()));
        let words = start.words();
        assert_eq!(
            words,
            [
                "restore",
                "master-stack",
                "pane",
                "view",
                "zoom",
                "view",
                "bsp",
                "row",
                "2",
                "500",
                "pane",
                "b",
                "500",
                "pane",
                "view",
                "focus",
                "1",
                "view",
                "master-stack",
                "pane",
                "view",
                "zoom"
            ]
        );
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        assert_eq!(Start::from_words(&words), Some(start));
        assert_eq!(Start::from_words(&["restore", "bsp", "pane", "a", "view"]), None, "a view with no layout");
        assert_eq!(
            Start::from_words(&["restore", "bsp", "pane", "a", "focus", "0", "zoom"]),
            Some(Start::Restore(restore(proto::SavedLayout { mode: panes::Mode::Bsp, root: pane("a"), focus: 0, zoom: true }, vec![]))),
            "as an earlier window wrote it"
        );
    }
}
