//! What the programs in the sessions say they do: `status`, `status --of` and `say`, and the
//! note of the files a session edited.

use std::path::{Path, PathBuf};

use subline_terminal_core::{
    activity::activity,
    worktree::{Tree, real, tree},
};
use subline_terminal_proto::{self as proto, Act, Activity, Request, SessionId, SessionInfo};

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

/// `status --of NAME...`: the line ([`row`]) of each session named, as it is now.
fn print_of(names: &[&str]) -> Result<()> {
    let mut daemon = super::connect().map_err(|_| "no daemon")?;
    let list = sessions(&mut daemon)?;
    let named = names.iter().map(|name| list.iter().find(|s| s.name == *name).ok_or_else(|| format!("no session {name}")));
    let named = named.collect::<std::result::Result<Vec<_>, _>>()?;
    let now = now_ms();
    for s in named {
        println!("{}", row(s, word(activity(s, now))));
        super::read(&mut daemon, proto::Target::Id(s.id));
    }
    Ok(())
}

fn set_status(id: SessionId, status: Option<(Activity, String)>) -> Result<()> {
    super::acted(&mut super::connect()?, &Request::numbered(id, Act::SetStatus(status)))
}

/// What `status` does to the note.
#[derive(Debug, PartialEq, Eq)]
pub enum Note {
    Keep,
    Set(String),
    /// A file written, as a path from `here`'s tree when it is in it.
    Edited(String, PathBuf),
}

/// The status said, with the note it had.
pub fn said(state: Activity, note: Note, old: &str) -> (Activity, String) {
    let note = match note {
        Note::Keep => old.to_owned(),
        Note::Set(n) => n,
        Note::Edited(file, here) => {
            let path = Path::new(&file);
            let path = if path.is_relative() { here.join(path) } else { path.to_owned() };
            let in_tree = |t: Tree| [path.clone(), real_file(&path)].into_iter().find_map(|p| p.strip_prefix(&t.root).ok().map(Path::to_owned));
            let shown = tree(&here).and_then(in_tree).unwrap_or(path);
            note_with(old, &shown.to_string_lossy())
        }
    };
    (state, note)
}

/// This session's status: `state` and its note changed so (none: said no more).
pub(super) fn set_own(list: &[SessionInfo], status: Option<(Activity, Note)>) -> Result<()> {
    let id = own_id(list)?;
    let old = list.iter().find(|s| s.id == id).and_then(|s| s.status.as_ref()).map(|s| s.note.as_str()).unwrap_or_default();
    set_status(id, status.map(|(state, note)| said(state, note, old)))
}

/// `status busy|idle|waiting [NOTE...] [--edited FILE]` or `status clear`: without a note the
/// one it had stays. `status --of NAME...` tells nothing, and prints what those sessions do.
pub fn status(words: &[&str]) -> Result<()> {
    const STATES: &str = "busy, idle, waiting, done, error or clear (or --of NAME... to read other sessions)";
    let status = match words {
        ["--of", names @ ..] if !names.is_empty() => return print_of(names),
        ["--of"] => return Err("status --of NAME...".into()),
        ["clear"] => None,
        [state, rest @ ..] => {
            let state = Activity::from_word(state).ok_or_else(|| format!("not a state: {state} ({STATES})"))?;
            let note = match rest {
                [] => Note::Keep,
                ["--edited", ..] => match options(rest, &[Opt::value(&["--edited"])]) {
                    Some(o) if o.rest.is_empty() => Note::Edited(o.value("--edited").unwrap_or_default().to_owned(), std::env::current_dir()?),
                    _ => return Err("--edited takes one file".into()),
                },
                note => Note::Set(note.join(" ")),
            };
            Some((state, note))
        }
        [] => return Err(format!("a state: {STATES}").into()),
    };
    set_own(&all()?, status)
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
        let edited = said(Activity::Busy, Note::Edited("src/a.rs".into(), main.join("src")), "").1;
        assert_eq!(edited, format!("edited {}", in_tree.display()), "relative to where it was said");
        assert_eq!(said(Activity::Busy, Note::Edited(main.join("b.rs").to_string_lossy().into(), main.clone()), "edited a.rs").1, "edited b.rs, a.rs");
        let elsewhere = dir.join("elsewhere").join("c.rs");
        let edited = said(Activity::Busy, Note::Edited(elsewhere.to_string_lossy().into(), main.clone()), "").1;
        assert_eq!(edited, format!("edited {}", elsewhere.display()), "outside the tree, as it was given");
        #[cfg(unix)]
        {
            // As macOS's /var is /private/var: the tree is found by its real path, the file named by the link's.
            std::os::unix::fs::symlink(&main, dir.join("link")).unwrap();
            let (link, written) = (dir.join("link"), dir.join("link/src/d.rs"));
            std::fs::write(&written, "").unwrap();
            assert_eq!(said(Activity::Busy, Note::Edited(written.to_string_lossy().into(), link.clone()), "").1, "edited src/d.rs");
            let gone = link.join("src/gone.rs").to_string_lossy().into_owned();
            assert_eq!(said(Activity::Busy, Note::Edited(gone, main), "").1, "edited src/gone.rs", "a file since deleted");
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
