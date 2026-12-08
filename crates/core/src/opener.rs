//! Links and files in the programs the settings name (`open.url`, `open.file`); what they leave
//! to the desktop goes to the window as `Effect::Open`.

use std::path::PathBuf;

use subline_terminal_proto as proto;

use crate::links::Place;

#[derive(Debug, PartialEq)]
pub enum Target {
    Url(String),
    /// A full path, or a `file:` link's.
    File(PathBuf),
}

pub fn target(link: &str) -> Target {
    let lower = link.to_ascii_lowercase();
    if let Some(path) = lower.starts_with("file://").then(|| file_path(&link["file://".len()..])).flatten() {
        return Target::File(path);
    }
    if std::path::Path::new(link).is_absolute() { Target::File(link.into()) } else { Target::Url(link.to_owned()) }
}

/// A `file:` link's path past `file://`: its host is this machine's unless it is another's on
/// Windows' network (`\\host\path`).
fn file_path(rest: &str) -> Option<PathBuf> {
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let path = percent_decoded(path)?;
    if cfg!(windows) {
        let path = match host {
            "" | "localhost" => path.strip_prefix('/')?.to_owned(),
            host => format!("//{host}{path}"),
        };
        return Some(path.replace('/', "\\").into());
    }
    Some(path.into()).filter(|p: &PathBuf| p.is_absolute())
}

fn percent_decoded(s: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(s.len());
    let mut rest = s.as_bytes();
    while let [b, more @ ..] = rest {
        if *b == b'%' {
            let hex = std::str::from_utf8(more.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &more[2..];
        } else {
            bytes.push(*b);
            rest = more;
        }
    }
    String::from_utf8(bytes).ok()
}

/// The command line `line` with `what` in place of each `{}`, or after it when it has none;
/// `{line}` and `{col}` are the place in a file, 1 when none was written.
pub(crate) fn command(line: &str, what: &str, place: Option<Place>) -> Vec<String> {
    let mut words = proto::command(line);
    if words.is_empty() {
        return words;
    }
    let (at_line, at_col) = place.map_or((1, 1), |(line, col)| (line, col.unwrap_or(1)));
    let placed = |w: &str| w.replace("{line}", &at_line.to_string()).replace("{col}", &at_col.to_string());
    if words.iter().any(|w| w.contains("{}")) {
        words.iter_mut().for_each(|w| *w = placed(w).replace("{}", what));
    } else {
        words.iter_mut().for_each(|w| *w = placed(w));
        words.push(what.to_owned());
    }
    words
}

/// The setting that gives `link` a program, and that program with its arguments; none when it
/// is the desktop's.
pub(crate) fn chosen(link: &str, place: Option<Place>, url: &str, file: &str) -> Option<(&'static str, Vec<String>)> {
    let (setting, words) = match target(link) {
        Target::File(path) if path.is_dir() => return None,
        Target::File(path) => ("open.file", command(file, &path.to_string_lossy(), place)),
        Target::Url(link) => ("open.url", command(url, &link, None)),
    };
    (!words.is_empty()).then_some((setting, words))
}

/// `words` run on their own, waited for on a thread; what kept it from starting is told.
pub(crate) fn run(setting: &str, words: &[String]) {
    let Some((program, args)) = words.split_first() else { return };
    // Windows' own search finds .exe alone: `code` is code.cmd.
    let found = proto::which(std::path::Path::new(program), std::env::var_os("PATH").as_deref()).unwrap_or_else(|| program.into());
    match std::process::Command::new(found).args(args).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(err) => eprintln!("subline-terminal: {setting}: {program}: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_goes_in_place_of_braces_or_last() {
        assert_eq!(command("firefox --new-tab", "https://x.org", None), ["firefox", "--new-tab", "https://x.org"]);
        assert_eq!(command("code --goto {} -r", "/a b", None), ["code", "--goto", "/a b", "-r"]);
        assert_eq!(
            command(r#""C:\Program Files\Notepad++\notepad++.exe" -n1 "{}""#, r"C:\a b.txt", None),
            [r"C:\Program Files\Notepad++\notepad++.exe", "-n1", r"C:\a b.txt"]
        );
        assert_eq!(command("open -a Safari --args --url={}", "x", None), ["open", "-a", "Safari", "--args", "--url=x"]);
        assert!(command("  ", "x", None).is_empty());
        assert_eq!(command("code --goto {}:{line}:{col}", "/a.rs", Some((12, Some(5)))), ["code", "--goto", "/a.rs:12:5"]);
        assert_eq!(command("code --goto {}:{line}:{col}", "/a.rs", Some((12, None))), ["code", "--goto", "/a.rs:12:1"]);
        assert_eq!(command("vim +{line}", "/a.rs", None), ["vim", "+1", "/a.rs"], "no place written is the first line");
    }

    #[test]
    fn a_full_path_or_a_file_link_is_a_file_and_the_rest_a_link() {
        assert_eq!(target("https://example.com/a"), Target::Url("https://example.com/a".into()));
        assert_eq!(target("mailto:me@example.com"), Target::Url("mailto:me@example.com".into()));
        assert_eq!(target("relative/path"), Target::Url("relative/path".into()));
        #[cfg(unix)]
        {
            assert_eq!(target("/etc/hosts"), Target::File("/etc/hosts".into()));
            assert_eq!(target("file:///tmp/a%20b"), Target::File("/tmp/a b".into()));
            assert_eq!(target("file://host/tmp/x"), Target::File("/tmp/x".into()), "ls --hyperlink's own host");
        }
        #[cfg(windows)]
        {
            assert_eq!(target(r"C:\x\y.txt"), Target::File(r"C:\x\y.txt".into()));
            assert_eq!(target("C:/x/y.txt"), Target::File("C:/x/y.txt".into()));
            assert_eq!(target("file:///C:/a%20b/c.txt"), Target::File(r"C:\a b\c.txt".into()));
            assert_eq!(target("file://server/share/x"), Target::File(r"\\server\share\x".into()));
        }
    }

    #[test]
    fn what_is_not_set_and_folders_are_the_desktops() {
        let dir = std::env::temp_dir();
        let link = dir.to_string_lossy().into_owned();
        assert_eq!(chosen(&link, None, "browser", "editor"), None, "a folder");
        assert_eq!(chosen("https://x.org", None, "", "editor"), None);
        let file = dir.join("subline-terminal-opened.txt").to_string_lossy().into_owned();
        assert_eq!(chosen(&file, None, "browser", ""), None);
        assert_eq!(chosen(&file, None, "browser", "editor"), Some(("open.file", vec!["editor".into(), file.clone()])));
        assert_eq!(chosen("https://x.org", None, "browser {}", "editor"), Some(("open.url", vec!["browser".into(), "https://x.org".into()])));
    }
}
