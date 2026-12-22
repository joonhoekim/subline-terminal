//! What a window asks of another machine's files: which of the paths written on the screen is
//! there and what is in it, the folders in a folder, and the top of a git work tree. Each
//! question is an `ssh HOST subline-terminal proxy --files` of its own over the machine's one
//! connection. The question goes in the data, so that no shell there reads a path; it and the
//! answer are written as the daemon's messages are, a file's contents following the answer.

use std::{
    fs::{File, Metadata},
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::Ordering,
};

use serde::{Deserialize, Serialize};

use super::{
    PROGRAM,
    again::{read_apart, read_so_far},
    dir, quiet_ssh,
    upload::{KEPT, Progress, clean, plain, private_folder, why},
};

/// How the folders of files fetched are named, in the system's temporary folder.
const FOLDER: &str = "slt-fetched-";
/// The most folders of a folder that are told.
const MOST: usize = 2000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Ask {
    /// The first of `tries` that is there, a relative one looked for in `cwd` and in the top of
    /// its work tree; its contents too, when it is no larger than `limit`.
    Find { cwd: Option<String>, tries: Vec<String>, limit: Option<u64> },
    /// The folders in the folder `path`, the user's own when it is empty.
    Folders { path: String },
    /// The top of the work tree `cwd` is in, else `cwd`.
    Top { cwd: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Answer {
    /// The try numbered `at`, and its size in bytes: when they were asked for, they follow.
    File {
        at: usize,
        path: String,
        size: u64,
    },
    Folder {
        at: usize,
        path: String,
    },
    /// Neither a file nor a folder.
    NoFile(String),
    Large(String),
    Missing,
    Folders(Folders),
    Failed(String),
}

/// A folder and the names of the folders in it, in order; `more` when not all are told.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folders {
    pub path: String,
    pub names: Vec<String>,
    pub more: bool,
}

/// What was found of the paths looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The try numbered `at`, its full path there, and the copy made of it here when one was
    /// asked for.
    File {
        at: usize,
        path: String,
        copy: Option<PathBuf>,
    },
    Folder {
        path: String,
    },
}

/// Why nothing came of a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Miss {
    Missing,
    NoFile(String),
    Large(String),
    Failed(String),
    Cancelled,
}

/// Looks on `host` for the first of `tries` that is there, a relative one from the folder
/// `cwd`; with a `limit`, a file no larger than that many bytes is copied here, to be read only.
pub fn find(host: &str, cwd: Option<String>, tries: Vec<String>, limit: Option<u64>, progress: &Progress) -> Result<Found, Miss> {
    let names: Vec<Option<String>> = tries.iter().map(|t| last_name(t).map(str::to_owned)).collect();
    ask(host, &Ask::Find { cwd, tries, limit }, progress, |answer, from| match answer {
        // Another name than the one asked for would be another kind of file.
        Answer::File { at, path, size } if shown_whole(&path) && names.get(at).is_some_and(|n| n.is_some() && n.as_deref() == last_name(&path)) => {
            let copy = match limit {
                Some(limit) if size > limit => return Err(Miss::Large(path)),
                Some(_) => Some(keep(&path, size, from, progress).map_err(|e| Miss::Failed(e.to_string()))?),
                None => None,
            };
            Ok(Found::File { at, path, copy })
        }
        Answer::Folder { path, .. } if shown_whole(&path) => Ok(Found::Folder { path }),
        answer => Err(missed(answer)),
    })
}

/// The folders in the folder `path` of `host`, or of this machine with none.
pub fn folders(host: Option<&str>, path: String) -> Result<Folders, Miss> {
    let taken = |answer| match answer {
        Answer::Folders(mut folders) if shown_whole(&folders.path) => {
            folders.names.retain(|n| nameable(n));
            folders.more |= folders.names.len() > MOST;
            folders.names.truncate(MOST);
            Ok(folders)
        }
        answer => Err(missed(answer)),
    };
    match host {
        Some(host) => ask(host, &Ask::Folders { path }, &Progress::default(), |answer, _| taken(answer)),
        None => taken(answered(&Ask::Folders { path }).0),
    }
}

/// The top of the work tree the folder `cwd` of `host` is in, else that folder.
pub fn top(host: &str, cwd: Option<String>) -> Result<String, Miss> {
    ask(host, &Ask::Top { cwd }, &Progress::default(), |answer, _| match answer {
        Answer::Folder { path, .. } if shown_whole(&path) => Ok(path),
        answer => Err(missed(answer)),
    })
}

fn missed(answer: Answer) -> Miss {
    let clean = |text: String| text.chars().filter(|c| !c.is_control()).take(300).collect();
    match answer {
        Answer::Missing => Miss::Missing,
        Answer::NoFile(path) => Miss::NoFile(clean(path)),
        Answer::Large(path) => Miss::Large(clean(path)),
        Answer::Failed(why) => Miss::Failed(clean(why)),
        _ => Miss::Failed("an answer that is none".into()),
    }
}

/// Whether `path`, told by another machine, is a full path that says all it is: a program here
/// is given it.
fn shown_whole(path: &str) -> bool {
    let bytes = path.as_bytes();
    let full = bytes.first() == Some(&b'/') || (bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/'));
    full && path.len() <= 4096 && !path.chars().any(char::is_control)
}

/// Whether a folder's name can be shown and typed, and is one name.
fn nameable(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.chars().any(char::is_control)
}

/// What a path ends in, when that is a name.
fn last_name(path: &str) -> Option<&str> {
    path.rsplit(['/', '\\']).next().filter(|n| !matches!(*n, "" | "." | ".." | "~"))
}

fn ask<T>(host: &str, question: &Ask, progress: &Progress, take: impl FnOnce(Answer, &mut dyn Read) -> Result<T, Miss>) -> Result<T, Miss> {
    let failed = |why: String| Miss::Failed(why);
    let folder = dir(&crate::paths::local_socket_path(), host);
    let mut command = quiet_ssh(&folder, host);
    command.arg(format!("{PROGRAM} proxy --files")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| failed(format!("ssh: {e}")))?;
    let (Some(mut to), Some(out), Some(err)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        return Err(failed("ssh: no pipes".into()));
    };
    progress.runs(child);
    let said = read_apart(Some(err));
    let mut from = BufReader::new(out);
    let answer = (|| {
        crate::write(&mut to, question).and_then(|()| to.flush()).ok()?;
        drop(to);
        crate::read(&mut from).ok().flatten()
    })();
    let came = match answer {
        Some(answer) => take(answer, &mut from),
        None => Err(failed(String::new())),
    };
    drop(from);
    // There is nothing more to come: a machine that does not end its side is not waited for.
    if !matches!(&came, Err(Miss::Failed(reason)) if reason.is_empty()) {
        progress.end();
    }
    progress.ended();
    match came {
        _ if progress.cancelled() => Err(Miss::Cancelled),
        Err(Miss::Failed(reason)) if reason.is_empty() => Err(failed(why(&read_so_far(&said), host))),
        came => came,
    }
}

/// `size` bytes of the file `path` of another machine, from `from`, kept in a private folder
/// here for a program to read.
fn keep(path: &str, size: u64, from: &mut dyn Read, progress: &Progress) -> io::Result<PathBuf> {
    let base = std::env::temp_dir();
    clean(&base, FOLDER, KEPT);
    keep_in(&base, path, size, from, progress)
}

fn keep_in(base: &Path, path: &str, size: u64, from: &mut dyn Read, progress: &Progress) -> io::Result<PathBuf> {
    progress.total.store(size, Ordering::Relaxed);
    let folder = private_folder(base, FOLDER)?;
    let copy = folder.join(plain(path));
    let written = (|| {
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o400);
        let mut file = options.open(&copy)?;
        let (mut buf, mut left) = (vec![0; 64 * 1024], size);
        while left > 0 {
            let most = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
            let n = from.read(&mut buf[..most])?;
            if n == 0 {
                return Err(io::Error::other("the file did not come whole"));
            }
            file.write_all(&buf[..n])?;
            left -= n as u64;
            progress.sent.fetch_add(n as u64, Ordering::Relaxed);
        }
        #[cfg(not(unix))]
        {
            let mut permissions = file.metadata()?.permissions();
            permissions.set_readonly(true);
            file.set_permissions(permissions)?;
        }
        file.flush()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_dir_all(&folder);
        return Err(e);
    }
    Ok(copy)
}

/// The other machine's end: a question read from `from`, answered on `to`.
pub fn serve(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let question = crate::read(from)?.ok_or_else(|| io::Error::other("no question"))?;
    let (answer, file) = answered(&question);
    crate::write(to, &answer)?;
    if let (Some(file), Answer::File { size, .. }) = (file, &answer) {
        io::copy(&mut file.take(*size), to)?;
    }
    to.flush()
}

fn answered(question: &Ask) -> (Answer, Option<File>) {
    match question {
        Ask::Find { cwd, tries, limit } => {
            let cwd = cwd.as_deref().map(Path::new).filter(|c| c.is_absolute());
            let top = cwd.and_then(work_tree);
            let there = tries.iter().enumerate().find_map(|(at, path)| {
                let places = [cwd, top.as_deref()];
                let (path, meta) = placed(path, &places).into_iter().find_map(|p| Some((p.clone(), p.metadata().ok()?)))?;
                Some((at, path, meta))
            });
            match there {
                Some((at, path, meta)) => told(at, &path, &meta, *limit),
                None => (Answer::Missing, None),
            }
        }
        Ask::Folders { path } => (listed(path).map_or_else(Answer::Failed, Answer::Folders), None),
        Ask::Top { cwd } => {
            let cwd = cwd.as_deref().map(PathBuf::from).or_else(std::env::home_dir).filter(|c| c.is_dir());
            let answer = cwd.map(|c| work_tree(&c).unwrap_or(c)).map(|top| Answer::Folder { at: 0, path: top.to_string_lossy().into_owned() });
            (answer.unwrap_or(Answer::Missing), None)
        }
    }
}

fn told(at: usize, path: &Path, meta: &Metadata, limit: Option<u64>) -> (Answer, Option<File>) {
    let words = path.to_string_lossy().into_owned();
    let answer = match limit {
        _ if meta.is_dir() => Answer::Folder { at, path: words },
        // A pipe or a device would be waited for without end.
        _ if !meta.is_file() => Answer::NoFile(words),
        Some(limit) if meta.len() > limit => Answer::Large(words),
        Some(_) => match File::open(path) {
            Ok(file) => return (Answer::File { at, path: words, size: meta.len() }, Some(file)),
            Err(e) => Answer::Failed(format!("{words}: {e}")),
        },
        None => Answer::File { at, path: words, size: meta.len() },
    };
    (answer, None)
}

/// Where `path` may be: in the home folder, as it is, or in each of `places`.
fn placed(path: &str, places: &[Option<&Path>]) -> Vec<PathBuf> {
    if path == "~" || path.starts_with("~/") {
        return std::env::home_dir().map(|home| home.join(path[1..].trim_start_matches('/'))).into_iter().collect();
    }
    if Path::new(path).is_absolute() {
        return vec![path.into()];
    }
    places.iter().flatten().map(|place| place.join(path)).collect()
}

/// The top of the git work tree `folder` is in.
fn work_tree(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find(|f| f.join(".git").exists()).map(Path::to_owned)
}

fn listed(path: &str) -> Result<Folders, String> {
    let home = std::env::home_dir();
    let folder = placed(if path.is_empty() { "~" } else { path }, &[home.as_deref()]).into_iter().next().ok_or("no home folder")?;
    let failed = |e: io::Error| format!("{}: {e}", folder.display());
    let mut names = Vec::new();
    let mut more = false;
    for entry in std::fs::read_dir(&folder).map_err(failed)?.flatten() {
        // A link to a folder is one to go into too.
        if !entry.file_type().is_ok_and(|t| t.is_dir() || (t.is_symlink() && entry.path().is_dir())) {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else { continue };
        if names.len() == MOST {
            more = true;
            break;
        }
        if nameable(&name) {
            names.push(name);
        }
    }
    // Those hidden last.
    names.sort_by_key(|n| (n.starts_with('.'), n.to_lowercase()));
    Ok(Folders { path: folder.to_string_lossy().into_owned(), names, more })
}

#[cfg(all(test, unix))]
mod tests {
    use subline_terminal_testkit::Scratch;

    use super::*;

    /// A work tree with a file in its folder `src` and one at its top.
    fn tree() -> Scratch {
        let base = Scratch::new("remote-files");
        std::fs::create_dir_all(base.join("tree/src/deep")).unwrap();
        std::fs::create_dir(base.join("tree/.git")).unwrap();
        std::fs::write(base.join("tree/src/a.rs"), "fn a() {}").unwrap();
        std::fs::write(base.join("tree/top.md"), "top").unwrap();
        base
    }

    fn asked(question: &Ask) -> (Answer, Vec<u8>) {
        let (mut sent, mut out) = (Vec::new(), Vec::new());
        crate::write(&mut sent, question).unwrap();
        serve(&mut sent.as_slice(), &mut out).unwrap();
        let mut out = out.as_slice();
        let answer = crate::read(&mut out).unwrap().unwrap();
        (answer, out.to_vec())
    }

    #[test]
    fn the_first_path_there_is_told_from_the_folder_then_from_the_top_of_its_work_tree() {
        let base = tree();
        let path = |name: &str| base.join(name).to_string_lossy().into_owned();
        let find = |tries: &[&str], limit| asked(&Ask::Find { cwd: Some(path("tree/src")), tries: tries.iter().map(|t| t.to_string()).collect(), limit });
        assert_eq!(find(&["a.rs에", "a.rs"], Some(100)), (Answer::File { at: 1, path: path("tree/src/a.rs"), size: 9 }, b"fn a() {}".to_vec()));
        assert_eq!(find(&["top.md"], None), (Answer::File { at: 0, path: path("tree/top.md"), size: 3 }, Vec::new()), "no contents unless asked for");
        assert_eq!(find(&["deep"], Some(100)).0, Answer::Folder { at: 0, path: path("tree/src/deep") });
        assert_eq!(find(&["a.rs"], Some(8)), (Answer::Large(path("tree/src/a.rs")), Vec::new()));
        assert_eq!(find(&["/dev/zero"], Some(8)).0, Answer::NoFile("/dev/zero".into()));
        assert_eq!(find(&["gone.rs"], Some(8)).0, Answer::Missing);
        assert_eq!(asked(&Ask::Top { cwd: Some(path("tree/src/deep")) }).0, Answer::Folder { at: 0, path: path("tree") });
        assert_eq!(asked(&Ask::Top { cwd: Some(path("")) }).0, Answer::Folder { at: 0, path: path("") }, "in no work tree");
    }

    #[test]
    fn the_folders_of_a_folder_are_listed_without_its_files_and_the_hidden_ones_last() {
        let base = tree();
        std::os::unix::fs::symlink(base.join("tree/src"), base.join("tree/Link")).unwrap();
        let listed = listed(&base.join("tree").to_string_lossy()).unwrap();
        assert_eq!(listed.names, ["Link", "src", ".git"]);
        assert!(super::listed("/no/such/folder").unwrap_err().contains("/no/such/folder"));
    }

    #[test]
    fn a_file_kept_is_private_and_read_only_and_one_cut_short_leaves_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let base = Scratch::new("remote-keep");
        let copy = keep_in(&base, "/far/../a b.rs", 4, &mut &b"data and more"[..], &Progress::default()).unwrap();
        assert_eq!((copy.file_name().unwrap().to_str(), std::fs::read(&copy).unwrap()), (Some("a b.rs"), b"data".to_vec()));
        assert_eq!(copy.metadata().unwrap().permissions().mode() & 0o777, 0o400);
        assert_eq!(copy.parent().unwrap().metadata().unwrap().permissions().mode() & 0o777, 0o700);
        std::fs::remove_dir_all(copy.parent().unwrap()).unwrap();
        assert!(keep_in(&base, "/a", 9, &mut &b"data"[..], &Progress::default()).is_err());
        assert_eq!(std::fs::read_dir(&*base).unwrap().count(), 0);
    }

    #[test]
    fn the_name_of_a_path_is_what_it_ends_in() {
        assert_eq!(["/a/b.md", "b.md", "~/b.md", "C:\\a\\b.md"].map(last_name), [Some("b.md"); 4]);
        assert_eq!(["/a/", "..", "a/..", "~", "."].map(last_name), [None; 5]);
    }

    #[test]
    fn a_path_told_that_is_not_full_or_hides_something_is_not_taken() {
        assert!(shown_whole("/a b/한글.rs") && shown_whole("C:\\a\\b"));
        for path in ["", "a.rs", "--flag", "~/a", "/a\nb", "/a\x1b[2J"] {
            assert!(!shown_whole(path), "{path:?}");
        }
    }
}
