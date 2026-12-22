//! Programs as the settings and the requests name them: a command line as its words, a program
//! found on PATH, and what tells one install of a program from another.

use std::path::PathBuf;

/// The command line that [`words`] reads as `words`.
pub fn line(words: &[String]) -> String {
    let plain = |c: char| !c.is_whitespace() && !matches!(c, '"' | '\'');
    let quoted = |w: &String| match w {
        w if !w.is_empty() && w.chars().all(plain) => w.clone(),
        // What `'…'` cannot hold is a `'`, put between two in `"…"`.
        w => format!("'{}'", w.replace('\'', "'\"'\"'")),
    };
    words.iter().map(quoted).collect::<Vec<_>>().join(" ")
}

/// A command line as its words: spaces part them, `"…"` and `'…'` keep them in one, `\"` is a
/// quote. Backslashes stay as they are, for Windows' paths.
pub fn words(line: &str) -> Vec<String> {
    let (mut out, mut word, mut started, mut quote) = (Vec::new(), String::new(), false, None);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (q, '\\') if q != Some('\'') && chars.peek() == Some(&'"') => {
                chars.next();
                word.push('"');
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if std::mem::take(&mut started) {
                    out.push(std::mem::take(&mut word));
                }
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (Some(q), c) if c == q => quote = None,
            (_, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(word);
    }
    out
}

/// A program and its arguments as the settings write them: a program's whole path, spaces and
/// all, or `words`.
pub fn command(line: &str) -> Vec<String> {
    let line = line.trim();
    if line.is_empty() {
        return Vec::new();
    }
    let whole = std::path::Path::new(line);
    if whole.is_absolute() && whole.is_file() { vec![line.to_owned()] } else { words(line) }
}

/// `program` as a file: itself when it has a folder, else found on `path`; on Windows, with
/// PATHEXT's endings when it has none.
pub fn which(program: &std::path::Path, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let candidates = |p: PathBuf| {
        #[cfg(windows)]
        let more: Vec<PathBuf> = match p.extension() {
            Some(_) => Vec::new(),
            None => {
                let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
                exts.split(';')
                    .filter(|e| !e.is_empty())
                    .map(|e| {
                        let mut name = p.clone().into_os_string();
                        name.push(e);
                        name.into()
                    })
                    .collect()
            }
        };
        #[cfg(unix)]
        let more: Vec<PathBuf> = Vec::new();
        std::iter::once(p).chain(more)
    };
    if program.components().count() > 1 {
        return candidates(program.to_owned()).find(|p| p.is_file());
    }
    std::env::split_paths(path?).flat_map(|d| candidates(d.join(program))).find(|p| p.is_file())
}

/// A program file's size and modification time: another install changes it.
pub fn stamp(path: &std::path::Path) -> String {
    let Ok(m) = std::fs::metadata(path) else { return String::new() };
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).unwrap_or_default();
    format!("{}-{}.{}", m.len(), t.as_secs(), t.subsec_nanos())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::path::Path;

    #[test]
    fn words_written_as_a_line_read_back_as_they_were() {
        let all = ["curl", "-H", "Title: {title}", "", "it's", "a \"b\" 'c'", "C:\\x y\\", "\\\""].map(str::to_owned);
        assert_eq!(words(&line(&all)), all);
        assert_eq!(line(&all[..3]), "curl -H 'Title: {title}'");
    }

    #[test]
    fn a_command_line_parts_at_spaces_but_not_in_quotes_and_keeps_backslashes() {
        let w = |s: &str| words(s);
        assert_eq!(w("  zsh   -l "), ["zsh", "-l"]);
        assert_eq!(w(r#""C:\Program Files\Git\bin\bash.exe" --login"#), [r"C:\Program Files\Git\bin\bash.exe", "--login"]);
        assert_eq!(w(r"wsl.exe ~ \\server\share C:\x\y"), ["wsl.exe", "~", r"\\server\share", r"C:\x\y"]);
        assert_eq!(w("pwsh -Command 'Write-Host \"hi there\"'"), ["pwsh", "-Command", "Write-Host \"hi there\""]);
        assert_eq!(w(r#"say \"quoted\" "a\"b" ''"#), ["say", "\"quoted\"", "a\"b", ""]);
        assert_eq!(w(r#"open --args"one two"x "unclosed rest"#), ["open", "--argsone twox", "unclosed rest"]);
        assert!(w(" \t ").is_empty());
    }

    #[test]
    fn a_whole_path_with_spaces_is_one_program() {
        let dir = std::env::temp_dir().join(format!("subline-terminal-command {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("a program");
        std::fs::write(&program, "").unwrap();
        let line = program.display().to_string();
        assert_eq!(command(&format!(" {line} ")), std::slice::from_ref(&line));
        assert_eq!(command(&format!("{line} -x")).len(), 4, "not a file: words");
        assert!(command("  ").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn programs_are_found_on_the_path_without_their_ending() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let found = which(Path::new("cmd"), Some(system.as_os_str())).unwrap();
        assert!(found.to_string_lossy().eq_ignore_ascii_case(&system.join("cmd.exe").to_string_lossy()), "{found:?}");
        assert!(which(Path::new("no-such-program"), Some(system.as_os_str())).is_none());
        assert!(which(&system.join("cmd"), None).is_some(), "a path, without PATH");
    }
}
