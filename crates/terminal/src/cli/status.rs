//! What the programs in the sessions say they do: `status`, `status --of` (`--why`) and `say`,
//! and the note of the files a session edited.

use std::path::{Path, PathBuf};

use subline_terminal_core::{
    activity::{self, Rule, activity, activity_waited_for},
    worktree::{Tree, real, tree},
};
use subline_terminal_proto::{self as proto, Act, Activity, Request, SessionId, SessionInfo, Teller};

use super::list::{all, own_id};
use super::wait::{row, word};
use super::{
    Result, now_ms, sessions,
    words::{Opt, options},
};

/// `real` for a file that may be gone (deleted since it was written): its folder's.
fn real_file(p: &Path) -> PathBuf {
    match (std::fs::canonicalize(p), p.parent(), p.file_name()) {
        (Ok(p), ..) => p,
        (Err(_), Some(dir), Some(name)) => real(dir).join(name),
        _ => p.to_owned(),
    }
}

/// `status --of NAME... [--why [--since MARK]]`: the line ([`row`]) of each session named, as
/// it is now, and with `why` how that is judged ([`why`]).
fn print_of(words: &[&str]) -> Result<()> {
    const USAGE: &str = "status --of NAME... [--why [--since MARK]]";
    let names: Vec<&str> = words.iter().copied().take_while(|w| !w.starts_with('-')).collect();
    let o = options(&words[names.len()..], &[Opt::flag(&["--why"]), Opt::value(&["--since"])])
        .filter(|o| o.rest.is_empty())
        .ok_or_else(|| super::Usage(USAGE.into()))?;
    if names.is_empty() || (o.has("--since") && !o.has("--why")) {
        return super::usage(USAGE);
    }
    let since =
        o.value("--since").map(|mark| mark.parse::<u64>().map_err(|_| super::Usage(format!("not a mark: {mark} (what `send --mark` printed)")))).transpose()?;
    let mut daemon = super::connect_to_running()?.ok_or("no daemon")?;
    let list = sessions(&mut daemon)?;
    let named = names.iter().map(|name| super::find(&list, name)).collect::<Result<Vec<_>>>()?;
    let now = now_ms();
    for s in named {
        println!("{}", row(s, word(activity(s, now))));
        if o.has("--why") {
            print!("{}", why(s, now, since));
        }
        super::read(&mut daemon, proto::Target::Id(s.id));
    }
    Ok(())
}

/// How long ago `ms` was, from `now`, in the largest unit that is not 0.
fn ago(ms: u64, now: u64) -> String {
    let s = now.saturating_sub(ms) / 1000;
    match s {
        0..60 => format!("{s}s ago"),
        60..3600 => format!("{}m ago", s / 60),
        3600..86400 => format!("{}h ago", s / 3600),
        _ => format!("{}d ago", s / 86400),
    }
}

/// The words for a rule a session's state is judged by.
fn rule_words(s: &SessionInfo, rule: Rule, now: u64) -> String {
    let secs = |ms: u64| format!("{:.1}s", ms as f64 / 1000.0);
    match rule {
        Rule::Ended => "it has ended".into(),
        Rule::Told => match (&s.status, s.told) {
            (Some(st), Some(told)) => {
                let by = match told.by {
                    Teller::Command => "the status command",
                    Teller::Report => "the program itself (OSC 7501)",
                    Teller::Hook => "a hook (subline-terminal hook)",
                };
                let changed = if told.changed_ms < st.since_ms { format!(", {} since {}", st.state.word(), ago(told.changed_ms, now)) } else { String::new() };
                format!("told by {by} {}{changed}; it goes when process group {} leaves the front", ago(st.since_ms, now), told.group)
            }
            _ => "told".into(),
        },
        Rule::Shell => "guessed: no program in front (a shell at its prompt)".into(),
        Rule::Rang => format!("guessed: it rang or asked for a notification at most {} before its last output", secs(activity::RANG_MS)),
        Rule::Wrote => format!("guessed: it wrote {} ago, less than {}", secs(now.saturating_sub(s.active_ms)), secs(activity::BUSY_MS)),
        Rule::Quiet => format!("guessed: quiet for {} or more", secs(activity::BUSY_MS)),
    }
}

/// Why session `s` is judged as it is: as the lists judge it, as `wait` does, and with `since`
/// whether that counts as after the mark for `wait --since`.
pub(super) fn why(s: &SessionInfo, now: u64, since: Option<u64>) -> String {
    let listed = activity::rule(s, now, false);
    let mut out = format!("  {}\n", rule_words(s, listed, now));
    let waited = activity::rule(s, now, true);
    if waited != listed {
        out += &format!("  wait sees {}: {}\n", word(activity_waited_for(s, now)), rule_words(s, waited, now));
    }
    if let Some(work) = &s.background {
        out += &format!("  goes on by itself after: {}\n", work.replace(char::is_control, " "));
    }
    if let Some(mark) = since {
        let came = activity::came_ms(s);
        out += &match () {
            _ if s.ended.is_some() => format!("  after {mark}: yes, an end always counts\n"),
            _ if came >= mark => format!("  after {mark}: yes, it came to that at {came}\n"),
            _ => format!("  after {mark}: no, it came to that at {came}, before the mark\n"),
        };
    }
    if let Some(agent) = s.program.as_deref().and_then(super::hook::Agent::named).filter(|_| s.status.is_none() && s.hook_ms.is_none()) {
        out += &format!("  no hook has told this session (subline-terminal hook {} --check)\n", agent.name());
    }
    out
}

/// What a status tells beside its state and note.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Beside {
    /// The folder the program works in.
    pub dir: Option<PathBuf>,
    /// Its agent conversation: the transcript, the command that opens it again.
    pub transcript: Option<String>,
    pub resume: Option<String>,
    /// It took what was typed.
    pub taken: bool,
    /// The work it leaves running, empty for none.
    pub background: Option<String>,
}

fn set_status(id: SessionId, status: Option<(Activity, String)>, by: Teller, beside: Beside) -> Result<()> {
    let Beside { dir, transcript, resume, taken, background } = beside;
    let agent = (transcript.is_some() || resume.is_some()).then_some((transcript, resume));
    let told = proto::Told { status, by, dir: dir.map(|d| d.to_string_lossy().into_owned()), agent, taken, background };
    super::acted(&mut super::connect()?, &Request::numbered(id, Act::SetStatus(told)))
}

/// What `status` does to the note.
#[derive(Debug, PartialEq, Eq)]
pub enum Note {
    Keep,
    Set(String),
    /// Files written, each as a path from `here`'s tree when it is in it.
    Edited(Vec<String>, PathBuf),
}

/// The status said, with the note it had.
pub fn said(state: Activity, note: Note, old: &str) -> (Activity, String) {
    let note = match note {
        Note::Keep => old.to_owned(),
        Note::Set(n) => n,
        Note::Edited(files, here) => {
            let tree = tree(&here);
            let shown = |file: &String| {
                let path = here.join(file);
                let in_tree = |t: &Tree| [path.clone(), real_file(&path)].into_iter().find_map(|p| p.strip_prefix(&t.root).ok().map(Path::to_owned));
                tree.as_ref().and_then(in_tree).unwrap_or(path)
            };
            files.iter().fold(old.to_owned(), |note, file| note_with(&note, &shown(file).to_string_lossy()))
        }
    };
    (state, note)
}

/// This session's status: `state` and its note changed so (none: said no more), told by `by`
/// with what it tells beside.
pub(super) fn set_own(list: &[SessionInfo], status: Option<(Activity, Note)>, by: Teller, beside: Beside) -> Result<()> {
    let id = own_id(list)?;
    let old = list.iter().find(|s| s.id == id).and_then(|s| s.status.as_ref()).map(|s| s.note.as_str()).unwrap_or_default();
    set_status(id, status.map(|(state, note)| said(state, note, old)), by, beside)
}

/// The words after a state: the options `--edited FILE`, `--dir PATH`, `--transcript PATH`,
/// `--resume CMD` and `--background TEXT` anywhere, the rest the note. Paths are made absolute from `here`.
pub fn status_words(words: &[&str], here: &Path) -> std::result::Result<(Note, Beside), String> {
    const OPTIONS: [&str; 5] = ["--edited", "--dir", "--transcript", "--resume", "--background"];
    let (mut note, mut given) = (Vec::new(), [None; 5]);
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match OPTIONS.iter().position(|o| o == word) {
            Some(i) => {
                let value = words.next().ok_or_else(|| format!("{word} takes a value"))?;
                match given[i] {
                    Some(_) => super::words::warn_repeated(&[word]),
                    None => given[i] = Some(*value),
                }
            }
            None => note.push(*word),
        }
    }
    let [edited, dir, transcript, resume, background] = given;
    let path = |p: &str| {
        let joined = here.join(p);
        std::fs::canonicalize(&joined).unwrap_or(joined)
    };
    let beside = Beside {
        dir: dir.map(path),
        transcript: transcript.map(|t| path(t).to_string_lossy().into_owned()),
        resume: resume.map(str::to_owned),
        taken: false,
        background: background.map(str::to_owned),
    };
    let note = match (edited, note.is_empty()) {
        (Some(file), true) => Note::Edited(vec![file.to_owned()], here.to_owned()),
        (Some(_), false) => return Err("--edited takes one file and no note".into()),
        (None, true) => Note::Keep,
        (None, false) => Note::Set(note.join(" ")),
    };
    Ok((note, beside))
}

/// `status busy|idle|waiting|done|error [NOTE...] [--edited FILE] [--dir PATH] [--transcript
/// PATH] [--resume CMD] [--background TEXT]` or `status clear`: without a note the one it had stays.
/// `status --of NAME...` tells nothing, and prints what those sessions do.
pub fn status(words: &[&str]) -> Result<()> {
    const STATES: &str = "busy, idle, waiting, done, error or clear (or --of NAME... to read other sessions)";
    let (status, beside) = match words {
        ["--of", rest @ ..] => return print_of(rest),
        ["clear"] => (None, Beside::default()),
        [state, rest @ ..] => {
            let state = Activity::from_word(state).ok_or_else(|| super::Usage(format!("not a state: {state} ({STATES})")))?;
            let (note, beside) = status_words(rest, &std::env::current_dir()?).map_err(super::Usage)?;
            if beside.background.is_some() && !matches!(state, Activity::Done | Activity::Idle) {
                return super::usage("--background goes with done or idle");
            }
            (Some((state, note)), beside)
        }
        [] => return super::usage(format!("a state: {STATES}")),
    };
    set_own(&all()?, status, Teller::Command, beside)
}

/// The last lines of `text` with anything on them, as a session's last lines.
pub fn last_lines(text: &str) -> Vec<String> {
    let said = text.lines().rev().map(str::trim).filter(|l| !l.is_empty());
    let mut last: Vec<String> = said.take(proto::TAIL_LINES).map(str::to_owned).collect();
    last.reverse();
    last
}

/// The last lines session `id` has to show are `text`'s; with none, its screen's again.
pub(super) fn set_said(id: SessionId, text: &str) -> Result<()> {
    super::acted(&mut super::connect()?, &Request::numbered(id, Act::Say(last_lines(text))))
}

/// `say [TEXT...]`: what this session last has to show, for a program whose screen does not
/// end in it; without text, the end of its screen again.
pub fn say(words: &[&str]) -> Result<()> {
    set_said(own_id(&all()?)?, &words.join(" "))
}

const EDITED: &str = "edited ";

/// The note with `file` the newest of the three last edited.
pub fn note_with(note: &str, file: &str) -> String {
    let mut files: Vec<&str> = note.strip_prefix(EDITED).map(|l| l.split(", ").collect()).unwrap_or_default();
    files.retain(|f| *f != file);
    files.insert(0, file);
    files.truncate(3);
    format!("{EDITED}{}", files.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::fixtures::*;

    #[test]
    fn a_status_keeps_its_note_sets_it_or_adds_a_file_from_its_tree() {
        let dir = scratch("said");
        repo(&dir);
        let main = dir.join("main");
        assert_eq!(said(Activity::Busy, Note::Keep, "x"), (Activity::Busy, "x".into()));
        assert_eq!(said(Activity::Idle, Note::Set("y".into()), "x").1, "y");
        // A path in the note is as the platform writes it.
        let in_tree = Path::new("src").join("src").join("a.rs");
        let edited = said(Activity::Busy, Note::Edited(vec!["src/a.rs".into()], main.join("src")), "").1;
        assert_eq!(edited, format!("edited {}", in_tree.display()), "relative to where it was said");
        assert_eq!(said(Activity::Busy, Note::Edited(vec![main.join("b.rs").to_string_lossy().into()], main.clone()), "edited a.rs").1, "edited b.rs, a.rs");
        let elsewhere = dir.join("elsewhere").join("c.rs");
        let edited = said(Activity::Busy, Note::Edited(vec![elsewhere.to_string_lossy().into()], main.clone()), "").1;
        assert_eq!(edited, format!("edited {}", elsewhere.display()), "outside the tree, as it was given");
        #[cfg(unix)]
        {
            // As macOS's /var is /private/var: the tree is found by its real path, the file named by the link's.
            std::os::unix::fs::symlink(&main, dir.join("link")).unwrap();
            let (link, written) = (dir.join("link"), dir.join("link/src/d.rs"));
            std::fs::write(&written, "").unwrap();
            assert_eq!(said(Activity::Busy, Note::Edited(vec![written.to_string_lossy().into()], link.clone()), "").1, "edited src/d.rs");
            let gone = link.join("src/gone.rs").to_string_lossy().into_owned();
            assert_eq!(said(Activity::Busy, Note::Edited(vec![gone], main), "").1, "edited src/gone.rs", "a file since deleted");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_note_keeps_the_three_files_last_edited() {
        let note = note_with("", "a.rs");
        assert_eq!(note, "edited a.rs");
        let note = ["b.rs", "c.rs", "a.rs", "d.rs"].iter().fold(note, |n, f| note_with(&n, f));
        assert_eq!(note, "edited d.rs, a.rs, c.rs");
        assert_eq!(note_with("migrating the db", "a.rs"), "edited a.rs", "a note of its own goes");
    }
}
