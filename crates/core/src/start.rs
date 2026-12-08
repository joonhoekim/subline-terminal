//! What a window is opened on, and the words of the command line that say it: the ones typed
//! (`new NAME`, `run PROGRAM`), and the ones a window writes for the window that takes its place
//! or opens beside it.

use subline_terminal_proto as proto;

use crate::{config::choice, panes};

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
    /// The session picker when there are sessions, else a new one.
    Pick,
    /// The newest layouts kept as windows closed, taken back from the daemon: one in this
    /// window, each other in a window of its own. With none kept, as `Pick`.
    Recent,
    New(Option<String>),
    Attach(String),
    /// A new session running this program and its arguments, by this name if one is given.
    Run {
        name: Option<String>,
        command: Vec<String>,
    },
    /// Panes as a window had them before a hot restart (`panes::write_args`).
    Restore(proto::Layout),
}

impl Start {
    /// What `Chosen` is with the settings' `start`.
    pub(crate) fn with_setting(self, start: StartOn) -> Self {
        match (self, start) {
            (Self::Chosen, StartOn::Recent) => Self::Recent,
            (Self::Chosen, StartOn::New) => Self::New(None),
            (said, _) => said,
        }
    }

    /// What a window is opened on, for the commands that open one.
    pub fn from_words(words: &[&str]) -> Option<Self> {
        Some(match words {
            [] => Self::Chosen,
            ["pick"] => Self::Pick,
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
            Self::Pick => vec!["pick".into()],
            Self::New(None) => vec!["new".into()],
            Self::New(Some(name)) => vec!["new".into(), name.clone()],
            Self::Attach(name) => vec!["attach".into(), name.clone()],
            Self::Run { name, command } => {
                let name = name.iter().flat_map(|name| ["--name".to_owned(), name.clone()]);
                ["run".to_owned()].into_iter().chain(name).chain(["--".to_owned()]).chain(command.iter().cloned()).collect()
            }
            Self::Restore(layout) => panes::write_args(layout),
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
    /// Shown beside the session it runs in, taking the keys when `focus`.
    pub beside: bool,
    pub focus: bool,
    pub name: Option<String>,
    /// The program and its arguments.
    pub command: Vec<String>,
}

/// The words after `run` (`[-d | --beside [--focus]] [--name NAME] [--] PROGRAM [ARGS...]`, the
/// options in any order).
pub fn run_words(mut words: &[&str]) -> Option<RunWords> {
    let (mut detached, mut beside, mut focus, mut name) = (false, false, false, None);
    loop {
        match words {
            [word, rest @ ..] if is_detached(word) && !detached => (detached, words) = (true, rest),
            ["--beside", rest @ ..] if !beside => (beside, words) = (true, rest),
            ["--focus", rest @ ..] if !focus => (focus, words) = (true, rest),
            ["--name", given, rest @ ..] if name.is_none() => (name, words) = (Some(given.to_string()), rest),
            ["--", rest @ ..] => {
                words = rest;
                break;
            }
            _ => break,
        }
    }
    let command: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    let fits = !command.is_empty() && !(detached && beside) && (beside || !focus);
    fits.then_some(RunWords { detached, beside, focus, name, command })
}

#[cfg(test)]
mod tests {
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
        assert_eq!(detached(&["-d", "-d", "x"]), Some((true, None, "-d x".into())), "the second -d is the program");
    }

    #[test]
    fn run_beside_takes_focus_and_a_name_and_is_not_a_windows() {
        let words = |w: &[&str]| run_words(w);
        let beside = |focus, name: Option<&str>, command: &[&str]| RunWords {
            detached: false,
            beside: true,
            focus,
            name: name.map(str::to_owned),
            command: command.iter().map(|w| w.to_string()).collect(),
        };
        assert_eq!(words(&["--beside", "--name", "w1", "--", "worker", "--focus"]), Some(beside(false, Some("w1"), &["worker", "--focus"])));
        assert_eq!(words(&["--focus", "--beside", "worker"]), Some(beside(true, None, &["worker"])));
        assert_eq!(words(&["--focus", "worker"]), None, "--focus only beside");
        assert_eq!(words(&["--beside", "-d", "worker"]), None, "beside or detached");
        assert_eq!(Start::from_words(&["run", "--beside", "worker"]), None, "not a window's");
    }

    #[test]
    fn restore_opens_a_window_on_the_layout_written() {
        let saved = proto::Layout { mode: panes::Mode::Bsp, root: proto::layout::Node::Pane("--x".into()), focus: 0, zoom: false };
        let args = panes::write_args(&saved);
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(words, ["restore", "bsp", "pane", "--x"]);
        assert_eq!(Start::from_words(&words), Some(Start::Restore(saved)));
        assert_eq!(Start::from_words(&["restore", "bsp", "pane"]), None, "no name");
    }
}
