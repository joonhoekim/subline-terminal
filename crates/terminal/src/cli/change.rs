//! A change to files that are the user's, such as an agent's settings: shown first, made when
//! the user says so, with a copy of each file as it was beside it.

use std::io::{BufRead, ErrorKind, IsTerminal, Write};
use std::path::{Path, PathBuf};

use super::Result;

/// What becomes of one file.
#[derive(Debug)]
pub struct Change {
    pub path: PathBuf,
    /// Its text now; none when there is no file.
    pub old: Option<String>,
    /// Its text after; none to remove it.
    pub new: Option<String>,
    /// Whether a copy of it stays: not of a file only this program writes.
    pub copy: bool,
}

/// How far a command goes with the changes it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    Ask,
    Yes,
    /// Shows them and makes none.
    Look,
}

impl Go {
    /// As the options after a command that changes say; none when they are others.
    pub fn told(options: &[&str]) -> Option<Self> {
        match options {
            [] => Some(Self::Ask),
            ["--yes"] => Some(Self::Yes),
            ["--dry-run"] => Some(Self::Look),
            _ => None,
        }
    }
}

/// What a copy is named after its file's name.
const COPY: &str = ".before-subline-terminal";

/// The longest settings file read.
const LONGEST: u64 = 16 << 20;

/// The text of the file `path`, none when it is not there.
pub fn text_of(path: &Path) -> Result<Option<String>> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound && !path.is_symlink() => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display()).into()),
        Ok(m) if !m.is_file() || m.len() > LONGEST => return Err(format!("{}: not a settings file", path.display()).into()),
        Ok(_) => {}
    }
    std::fs::read_to_string(path).map(Some).map_err(|e| format!("{}: {e}", path.display()).into())
}

/// The path with `more` after its name.
fn beside(path: &Path, more: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(more);
    path.with_file_name(name)
}

impl Change {
    /// The change as a diff, without colours.
    pub fn shown(&self) -> String {
        let at = self.path.display();
        let head = match (&self.old, &self.new) {
            (None, _) => format!("{at} (a new file)"),
            (_, None) => format!("{at} (removed)"),
            _ => at.to_string(),
        };
        format!("{head}\n{}", diff(self.old.as_deref().unwrap_or_default(), self.new.as_deref().unwrap_or_default()))
    }

    /// An error when the file is another one than was read.
    fn current(&self) -> Result<()> {
        if text_of(&self.path)? == self.old { Ok(()) } else { Err(format!("{} was changed meanwhile: left as it is", self.path.display()).into()) }
    }

    /// Makes it, unless the file is another one than was read. The copy's path when one is kept.
    pub(super) fn make(&self) -> Result<Option<PathBuf>> {
        let at = self.path.display();
        let wrong = |e: std::io::Error| format!("{at}: {e}: left as it is (is it kept by another tool, or read-only?)");
        self.current()?;
        let Some(new) = &self.new else {
            std::fs::remove_file(&self.path).map_err(wrong)?;
            return Ok(None);
        };
        std::fs::create_dir_all(self.path.parent().unwrap_or(Path::new("."))).map_err(wrong)?;
        // A link to a folder of dotfiles stays one, and what it leads to is changed.
        let file = if self.old.is_some() { std::fs::canonicalize(&self.path).map_err(wrong)? } else { self.path.clone() };
        let mut temp = tempfile::NamedTempFile::new_in(file.parent().unwrap_or(Path::new("."))).map_err(wrong)?;
        temp.write_all(new.as_bytes()).map_err(wrong)?;
        let mut kept = None;
        if let Some(old) = &self.old {
            let as_it_was = std::fs::metadata(&file).map_err(wrong)?;
            if as_it_was.permissions().readonly() {
                return Err(wrong(ErrorKind::PermissionDenied.into()).into());
            }
            like(temp.as_file(), &as_it_was).map_err(wrong)?;
            if self.copy {
                kept = Some(keep(&self.path, old, &as_it_was).map_err(|e| format!("{at}: {e}: nothing is changed without a copy"))?);
            }
        }
        temp.as_file().sync_all().map_err(wrong)?;
        // Writing took a moment, in which another program may have written it.
        self.current()?;
        if self.old.is_some() { temp.persist(&file) } else { temp.persist_noclobber(&file) }.map_err(|e| wrong(e.error))?;
        Ok(kept)
    }
}

/// Gives a new file the mode and the owner of the one it stands for.
fn like(file: &std::fs::File, old: &std::fs::Metadata) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let new = file.metadata()?;
        if (new.uid(), new.gid()) != (old.uid(), old.gid()) {
            std::os::unix::fs::fchown(file, Some(old.uid()), Some(old.gid()))?;
        }
    }
    file.set_permissions(old.permissions())
}

/// Keeps `text` beside `path`, with the mode it has there: the settings may hold a secret. A
/// copy of another text stays, and the new one gets a number.
fn keep(path: &Path, text: &str, was: &std::fs::Metadata) -> std::io::Result<PathBuf> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    temp.write_all(text.as_bytes())?;
    like(temp.as_file(), was)?;
    temp.as_file().sync_all()?;
    for number in 1.. {
        let copy = beside(path, &if number == 1 { COPY.to_owned() } else { format!("{COPY}-{number}") });
        if std::fs::read(&copy).is_ok_and(|there| there == text.as_bytes()) {
            return Ok(copy);
        }
        match temp.persist_noclobber(&copy) {
            Ok(_) => return Ok(copy),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => temp = e.file,
            Err(e) => return Err(e.error),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Shows `changes` on stdout and makes them as far as `go` says. Whether they were made.
pub fn offer(changes: &[Change], go: Go) -> Result<bool> {
    for change in changes {
        println!("{}", change.shown());
    }
    match go {
        Go::Look => return Ok(false),
        Go::Yes => {}
        Go::Ask if !std::io::stdin().is_terminal() => return Err("nothing is changed: --yes makes the change shown".into()),
        Go::Ask => {
            eprint!("Make this change? [y/N] ");
            let mut answer = String::new();
            std::io::stdin().lock().read_line(&mut answer)?;
            if !matches!(answer.trim(), "y" | "Y" | "yes") {
                eprintln!("nothing is changed");
                return Ok(false);
            }
        }
    }
    // None is made when one of them cannot be.
    changes.iter().try_for_each(Change::current)?;
    for change in changes {
        if let Some(copy) = change.make()? {
            eprintln!("{} as it was is kept in {}", change.path.display(), copy.display());
        }
    }
    Ok(true)
}

/// Lines more than this on both sides are not compared one by one.
const COMPARED: usize = 4_000_000;
/// The unchanged lines shown round a change.
const ROUND: usize = 1;

/// What differs between two texts, line by line: `-` and `+`, with a line round each.
pub fn diff(old: &str, new: &str) -> String {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[same..].iter().rev().zip(new[same..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[same..old.len() - tail], &new[same..new.len() - tail]);
    let mut lines: Vec<(char, &str)> = old[..same].iter().map(|l| (' ', *l)).collect();
    if a.len().saturating_mul(b.len()) > COMPARED {
        lines.extend(a.iter().map(|l| ('-', *l)).chain(b.iter().map(|l| ('+', *l))));
    } else {
        // The length of the longest common part of what follows each pair of lines.
        let wide = b.len() + 1;
        let mut common = vec![0u32; (a.len() + 1) * wide];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                common[i * wide + j] = if a[i] == b[j] { common[(i + 1) * wide + j + 1] + 1 } else { common[(i + 1) * wide + j].max(common[i * wide + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                lines.push((' ', a[i]));
                (i, j) = (i + 1, j + 1);
            } else if j == b.len() || i < a.len() && common[(i + 1) * wide + j] >= common[i * wide + j + 1] {
                lines.push(('-', a[i]));
                i += 1;
            } else {
                lines.push(('+', b[j]));
                j += 1;
            }
        }
    }
    lines.extend(old[old.len() - tail..].iter().map(|l| (' ', *l)));
    let mut out = String::new();
    let mut left_out = false;
    for (i, (mark, line)) in lines.iter().enumerate() {
        let near = &lines[i.saturating_sub(ROUND)..lines.len().min(i + ROUND + 1)];
        if near.iter().all(|(m, _)| *m == ' ') {
            left_out = true;
            continue;
        }
        if std::mem::take(&mut left_out) && !out.is_empty() {
            out += "  ...\n";
        }
        // A file's text does not steer the terminal it is shown on.
        let line: String = line.chars().map(|c| if c.is_control() && c != '\t' { '\u{fffd}' } else { c }).collect();
        out += format!("{mark} {line}").trim_end();
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use subline_terminal_testkit::Scratch;

    use super::*;

    #[test]
    fn a_diff_has_what_changed_with_a_line_round_it() {
        assert_eq!(diff("a\nb\nc\nd\ne\nf\ng\n", "a\nB\nc\nd\ne\nf\ng\nh\n"), "  a\n- b\n+ B\n  c\n  ...\n  g\n+ h\n");
        assert_eq!(diff("", "x\u{1b}[2J\n"), "+ x\u{fffd}[2J\n");
        assert_eq!(diff("same\n", "same\n"), "");
        assert_eq!(diff("1\n2\n3\n", "2\n3\n1\n"), "- 1\n  2\n  3\n+ 1\n");
    }

    #[test]
    fn a_change_keeps_a_copy_and_leaves_a_file_changed_meanwhile() {
        let dir = Scratch::new("change");
        let path = dir.join("settings.json");
        std::fs::write(&path, "old").unwrap();
        let change = Change { path: path.clone(), old: Some("old".into()), new: Some("new".into()), copy: true };
        let copy = change.make().unwrap().unwrap();
        assert_eq!((std::fs::read_to_string(&path).unwrap(), std::fs::read_to_string(copy).unwrap()), ("new".into(), "old".into()));
        assert!(change.make().unwrap_err().to_string().contains("changed meanwhile"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn an_earlier_copy_is_never_written_over() {
        let dir = Scratch::new("change-copies");
        let path = dir.join("settings.json");
        let change = |old: &str, new: &str| {
            std::fs::write(&path, old).unwrap();
            let copy = Change { path: path.clone(), old: Some(old.into()), new: Some(new.into()), copy: true }.make().unwrap().unwrap();
            assert_eq!(std::fs::read_to_string(&copy).unwrap(), old);
            copy
        };
        let first = change("mine", "with the hook");
        let second = change("edited by hand", "x");
        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "mine");
        assert_eq!(change("mine", "again"), first, "one copy of one text");
        assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link_and_a_read_only_file_as_it_is() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Scratch::new("change-link");
        let (real, link) = (dir.join("real.json"), dir.join("settings.json"));
        std::fs::write(&real, "old").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        Change { path: link.clone(), old: Some("old".into()), new: Some("new".into()), copy: true }.make().unwrap();
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o440)).unwrap();
        let refused = Change { path: link, old: Some("new".into()), new: Some("x".into()), copy: true }.make().unwrap_err();
        assert!(refused.to_string().contains("read-only"), "{refused}");
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
    }
}
