//! The shell's prompt drawn by the terminal: `subline-terminal prompt`, which bash's
//! integration calls before each prompt, writes the PS1 of the theme `prompt.theme` names.
//! A theme is data (`themes/*.toml`): how segments join (ribbons, pills, plain text), on one
//! line or two, which segments in which order, and their colours, so new ones need no code.

use std::{collections::HashMap, path::Path};

use serde::Deserialize;

/// The themes the terminal carries, by name, with "shell" (the prompt bash already has) last.
pub const THEMES: &[(&str, &str)] = &[
    ("ribbon", include_str!("../themes/ribbon.toml")),
    ("line", include_str!("../themes/line.toml")),
    ("minimal", include_str!("../themes/minimal.toml")),
    ("ribbon-slant", include_str!("../themes/ribbon-slant.toml")),
    ("ribbon-dusk", include_str!("../themes/ribbon-dusk.toml")),
    ("ribbon-frame", include_str!("../themes/ribbon-frame.toml")),
    ("frame-arc", include_str!("../themes/frame-arc.toml")),
    ("frame-bar", include_str!("../themes/frame-bar.toml")),
    ("frame-box", include_str!("../themes/frame-box.toml")),
    ("quiet-mono", include_str!("../themes/quiet-mono.toml")),
    ("quiet-accent", include_str!("../themes/quiet-accent.toml")),
    ("quiet-margin", include_str!("../themes/quiet-margin.toml")),
    ("bold-arcade", include_str!("../themes/bold-arcade.toml")),
    ("bold-candy", include_str!("../themes/bold-candy.toml")),
    ("bold-pixel", include_str!("../themes/bold-pixel.toml")),
];

/// Where themes of one's own are: `themes/NAME.toml` beside the settings file.
pub fn themes_dir() -> std::path::PathBuf {
    crate::config::path().with_file_name("themes")
}

/// The themes to choose from: those carried, those of one's own, and "shell".
pub fn names() -> Vec<String> {
    let mut own: Vec<String> = std::fs::read_dir(themes_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".toml").map(str::to_owned))
        .filter(|n| !THEMES.iter().any(|(t, _)| t == n) && n != "shell")
        .collect();
    own.sort();
    THEMES.iter().map(|(n, _)| n.to_string()).chain(own).chain(["shell".to_owned()]).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Coloured blocks, an arrow from each into the next.
    Ribbon,
    /// Coloured blocks with round ends, apart.
    Pill,
    /// Coloured words with a separator between.
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    /// The whole path, home as ~.
    Full,
    /// Each folder on the way as its first letter, the last whole.
    #[default]
    Short,
    /// The last folder alone.
    Base,
}

/// A colour: one of the 256 (the 16 named first, so a theme follows the palette), or "#rrggbb".
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Colour {
    Indexed(u8),
    Hex(String),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub about: String,
    pub style: Style,
    #[serde(default = "one")]
    pub lines: u8,
    /// Between segments: the arrow for ribbons, a space for pills, " · " for text.
    pub separator: Option<String>,
    /// Ribbons only: the shape before the first and after the last (default: none, the arrow).
    pub begin: Option<String>,
    pub end: Option<String>,
    /// A blank line above each prompt.
    #[serde(default)]
    pub space_before: bool,
    /// Text segments and the mark in bold (the default) or not.
    #[serde(default = "yes")]
    pub bold: bool,
    /// Before the first line, and before the mark on the line typed on.
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub input_start: String,
    pub segments: Vec<String>,
    /// The mark before the cursor.
    pub char: String,
    #[serde(default)]
    pub dir: Dir,
    /// Before a segment's text, by segment.
    #[serde(default)]
    pub prefix: HashMap<String, String>,
    /// By segment: [fg] or [fg, bg]; and `char`, `char_error`, `frame` (start, separators).
    #[serde(default)]
    pub colors: HashMap<String, ColourSpec>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum ColourSpec {
    One(Colour),
    Pair(Vec<Colour>),
}

fn one() -> u8 {
    1
}

fn yes() -> bool {
    true
}

/// What the prompt is about: where, what came of the last command, and so on.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub cwd: String,
    pub home: String,
    pub git: Option<String>,
    pub status: i32,
    pub duration_ms: Option<u64>,
    /// HH:MM, the device's clock.
    pub time: String,
    pub session: Option<String>,
    /// user@host when the shell runs over SSH.
    pub host: Option<String>,
}

/// The theme of that name, carried or of one's own; why not, when it cannot be read.
pub fn load(name: &str) -> Result<Theme, String> {
    if let Some((_, text)) = THEMES.iter().find(|(n, _)| *n == name) {
        return toml::from_str(text).map_err(|e| e.to_string());
    }
    if name.contains('/') || name.is_empty() {
        return Err(format!("no theme {name:?}"));
    }
    let path = themes_dir().join(format!("{name}.toml"));
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("no theme {name:?} (carried: {}; or {})", THEMES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", "), path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn theme(name: &str) -> Option<Theme> {
    load(name).ok()
}

/// The branch checked out in `dir` or a folder above it, read from git's own files.
pub fn git_branch(dir: &Path) -> Option<String> {
    let mut at = Some(dir);
    while let Some(d) = at {
        let dot = d.join(".git");
        let git = if dot.is_file() {
            // A worktree or submodule: `gitdir: …`.
            let text = std::fs::read_to_string(&dot).ok()?;
            let to = text.trim().strip_prefix("gitdir: ")?;
            d.join(to)
        } else {
            dot
        };
        if let Ok(head) = std::fs::read_to_string(git.join("HEAD")) {
            let head = head.trim();
            return Some(match head.strip_prefix("ref: refs/heads/") {
                Some(branch) => branch.to_owned(),
                None => head.chars().take(7).collect(),
            });
        }
        at = d.parent();
    }
    None
}

#[cfg(windows)]
fn local_time() -> String {
    // Safety: GetLocalTime fills the struct given.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

#[cfg(unix)]
fn local_time() -> String {
    // Safety: localtime_r fills the struct given from the time given.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return String::new();
        }
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

impl Context {
    /// As the shell's environment says; the last command's status and time given.
    pub fn here(status: i32, duration_ms: Option<u64>) -> Self {
        let cwd = std::env::var("PWD").ok().or_else(|| std::env::current_dir().ok().map(|p| p.display().to_string())).unwrap_or_default();
        let host = std::env::var_os("SSH_CONNECTION").map(|_| {
            let user = std::env::var("USER").unwrap_or_default();
            #[cfg(windows)]
            let host = std::env::var("COMPUTERNAME").unwrap_or_default();
            #[cfg(unix)]
            let mut name = [0u8; 256];
            // Safety: gethostname writes at most the length given into the buffer.
            #[cfg(unix)]
            let host = if unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) } == 0 {
                String::from_utf8_lossy(&name[..name.iter().position(|&b| b == 0).unwrap_or(0)]).into_owned()
            } else {
                String::new()
            };
            format!("{user}@{host}")
        });
        Self {
            git: git_branch(Path::new(&cwd)),
            cwd,
            home: std::env::var("HOME").unwrap_or_default(),
            status,
            duration_ms,
            time: local_time(),
            session: std::env::var("SUBLINE_TERMINAL_SESSION").ok().filter(|s| !s.is_empty()),
            host,
        }
    }
}

fn dir_text(c: &Context, style: Dir) -> String {
    let path = match c.cwd.strip_prefix(&c.home) {
        Some(rest) if !c.home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => c.cwd.clone(),
    };
    match style {
        Dir::Full => path,
        Dir::Base => path.rsplit('/').find(|p| !p.is_empty()).unwrap_or("/").to_owned(),
        Dir::Short => {
            let parts: Vec<&str> = path.split('/').collect();
            let last = parts.len().saturating_sub(1);
            parts
                .iter()
                .enumerate()
                .map(
                    |(i, p)| {
                        if i == last || p.is_empty() || *p == "~" { p.to_string() } else { p.chars().take(if p.starts_with('.') { 2 } else { 1 }).collect() }
                    },
                )
                .collect::<Vec<_>>()
                .join("/")
        }
    }
}

fn duration_text(ms: u64) -> String {
    match ms {
        ..60_000 => format!("{:.1}s", ms as f64 / 1000.0),
        60_000..3_600_000 => format!("{}m {}s", ms / 60_000, ms / 1000 % 60),
        _ => format!("{}h {}m", ms / 3_600_000, ms / 60_000 % 60),
    }
}

/// A segment's text, or none when it has nothing to say.
fn segment(name: &str, theme: &Theme, c: &Context) -> Option<String> {
    let text = match name {
        "dir" => Some(dir_text(c, theme.dir)),
        "git" => c.git.clone(),
        "status" => (c.status != 0).then(|| c.status.to_string()),
        "duration" => c.duration_ms.filter(|&ms| ms >= 2000).map(duration_text),
        "time" => Some(c.time.clone()).filter(|t| !t.is_empty()),
        "session" => c.session.clone(),
        "host" => c.host.clone(),
        _ => None,
    }?;
    let prefix = theme.prefix.get(name).cloned().unwrap_or_else(|| match name {
        "status" => "✘ ".into(),
        _ => String::new(),
    });
    Some(format!("{prefix}{text}"))
}

/// An SGR parameter for a colour, as foreground or background.
fn sgr(colour: &Colour, fg: bool) -> String {
    match colour {
        Colour::Indexed(i) if *i < 8 => format!("{}", if fg { 30 } else { 40 } + *i as u32),
        Colour::Indexed(i) if *i < 16 => format!("{}", if fg { 90 } else { 100 } + *i as u32 - 8),
        Colour::Indexed(i) => format!("{};5;{i}", if fg { 38 } else { 48 }),
        Colour::Hex(h) => {
            let v = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap_or(0);
            format!("{};2;{};{};{}", if fg { 38 } else { 48 }, v >> 16 & 255, v >> 8 & 255, v & 255)
        }
    }
}

/// An escape, hidden from bash's count of the prompt's width.
fn esc(params: &str) -> String {
    format!("\\[\x1b[{params}m\\]")
}

/// Text as bash's prompt expansion leaves it alone.
fn plain(text: &str) -> String {
    text.replace('\\', "\\\\").replace('$', "\\$").replace('`', "\\`")
}

fn pair(theme: &Theme, key: &str, fg: u8, bg: Option<u8>) -> (Colour, Option<Colour>) {
    match theme.colors.get(key) {
        Some(ColourSpec::One(c)) => (c.clone(), bg.map(Colour::Indexed)),
        Some(ColourSpec::Pair(v)) => (v.first().cloned().unwrap_or(Colour::Indexed(fg)), v.get(1).cloned().or(bg.map(Colour::Indexed))),
        None => (Colour::Indexed(fg), bg.map(Colour::Indexed)),
    }
}

/// The PS1 the theme makes of the context.
pub fn render(theme: &Theme, c: &Context) -> String {
    let segments: Vec<(String, Colour, Option<Colour>)> = theme
        .segments
        .iter()
        .filter_map(|name| {
            let text = segment(name, theme, c)?;
            let (fg, bg) = pair(theme, name, 0, (theme.style != Style::Text).then_some(12));
            Some((text, fg, bg))
        })
        .collect();
    let (frame, _) = pair(theme, "frame", 8, None);
    let mut out = String::new();
    if theme.space_before {
        out += "\n";
    }
    if !theme.start.is_empty() {
        out += &format!("{}{}{}", esc(&sgr(&frame, true)), plain(&theme.start), esc("0"));
    }
    match theme.style {
        Style::Ribbon => {
            let arrow = theme.separator.clone().unwrap_or_else(|| "\u{e0b0}".into());
            for (i, (text, fg, bg)) in segments.iter().enumerate() {
                let bg = bg.clone().unwrap_or(Colour::Indexed(12));
                if let (0, Some(begin)) = (i, &theme.begin) {
                    out += &format!("{}{}", esc(&format!("0;{}", sgr(&bg, true))), plain(begin));
                }
                if i > 0 {
                    let prev = segments[i - 1].2.clone().unwrap_or(Colour::Indexed(12));
                    out += &format!("{}{}", esc(&format!("{};{}", sgr(&prev, true), sgr(&bg, false))), plain(&arrow));
                }
                out += &format!("{} {} ", esc(&format!("0;{};{}", sgr(fg, true), sgr(&bg, false))), plain(text));
            }
            if let Some((_, _, bg)) = segments.last() {
                let end = theme.end.clone().unwrap_or_else(|| arrow.clone());
                out += &format!("{}{}{}", esc(&format!("0;{}", sgr(&bg.clone().unwrap_or(Colour::Indexed(12)), true))), plain(&end), esc("0"));
            }
        }
        Style::Pill => {
            let gap = theme.separator.clone().unwrap_or_else(|| " ".into());
            for (i, (text, fg, bg)) in segments.iter().enumerate() {
                let bg = bg.clone().unwrap_or(Colour::Indexed(12));
                if i > 0 {
                    out += &plain(&gap);
                }
                out += &format!(
                    "{}\u{e0b6}{} {} {}\u{e0b4}{}",
                    esc(&sgr(&bg, true)),
                    esc(&format!("{};{}", sgr(fg, true), sgr(&bg, false))),
                    plain(text),
                    esc(&format!("0;{}", sgr(&bg, true))),
                    esc("0")
                );
            }
        }
        Style::Text => {
            let between = theme.separator.clone().unwrap_or_else(|| " · ".into());
            for (i, (text, fg, _)) in segments.iter().enumerate() {
                if i > 0 {
                    out += &format!("{}{}{}", esc(&sgr(&frame, true)), plain(&between), esc("0"));
                }
                out += &format!("{}{}{}", esc(&format!("{}{}", if theme.bold { "1;" } else { "" }, sgr(fg, true))), plain(text), esc("0"));
            }
        }
    }
    let (mark, _) = pair(theme, if c.status == 0 { "char" } else { "char_error" }, if c.status == 0 { 10 } else { 9 }, None);
    if theme.lines >= 2 {
        out += "\n";
        if !theme.input_start.is_empty() {
            out += &format!("{}{}{}", esc(&sgr(&frame, true)), plain(&theme.input_start), esc("0"));
        }
    } else if !segments.is_empty() || !theme.start.is_empty() {
        out += " ";
    }
    out += &format!("{}{}{} ", esc(&format!("{}{}", if theme.bold { "1;" } else { "" }, sgr(&mark, true))), plain(&theme.char), esc("0"));
    out
}

/// The prompt as it shows, for looking at: bash's \[ \] markers out, its escapes undone.
pub fn shown(ps1: &str) -> String {
    let mut out = String::new();
    let mut chars = ps1.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('[') | Some(']') => {}
                Some(o) => out.push(o),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

/// The few moments the demo and the settings' preview show a theme in.
pub fn moments() -> Vec<Context> {
    let home = std::env::var("HOME").unwrap_or_default();
    vec![
        Context {
            cwd: format!("{home}/git/subline-terminal/crates"),
            home: home.clone(),
            git: Some("main".into()),
            time: "09:41".into(),
            session: Some("claude".into()),
            ..Default::default()
        },
        Context {
            cwd: format!("{home}/git/subline-terminal/crates"),
            home: home.clone(),
            git: Some("feature/prompt".into()),
            status: 1,
            duration_ms: Some(12_300),
            time: "09:42".into(),
            session: Some("claude".into()),
            ..Default::default()
        },
        Context { cwd: "/etc/systemd/system".into(), home: home.clone(), time: "09:43".into(), host: Some("user@tablet".into()), ..Default::default() },
    ]
}

/// `prompt --demo [NAME…]`: each theme (all, when none is named) in the same few moments, one
/// under another, to compare them on one screen.
pub fn demo(wanted: &[&str]) -> String {
    let moments = moments();
    let all = names();
    let names: Vec<String> =
        if wanted.is_empty() { all.into_iter().filter(|n| n != "shell").collect() } else { wanted.iter().map(|n| n.to_string()).collect() };
    let mut out = String::new();
    for name in names {
        match load(&name) {
            Ok(t) => {
                out += &format!("\x1b[1;38;5;12m{name}\x1b[0m \x1b[38;5;8m{}\x1b[0m\n", t.about);
                for m in &moments {
                    let shown = shown(&render(&Theme { space_before: false, ..t.clone() }, m));
                    out += &format!("{shown}ls -l\n");
                }
                out += "\n";
            }
            Err(why) => out += &format!("\x1b[31m{name}: {why}\x1b[0m\n\n"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a person sees of a PS1: its escapes out.
    fn visible(ps1: &str) -> String {
        let text = shown(ps1);
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for e in chars.by_ref() {
                    if e.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    fn context() -> Context {
        Context {
            cwd: "/home/me/git/sub$line".into(),
            home: "/home/me".into(),
            git: Some("main".into()),
            status: 0,
            duration_ms: Some(3200),
            time: "09:05".into(),
            session: Some("work".into()),
            host: None,
        }
    }

    #[test]
    fn every_theme_carried_reads_and_draws() {
        for (name, _) in THEMES {
            let t = theme(name).unwrap_or_else(|| panic!("{name} reads"));
            let ps1 = render(&t, &context());
            assert!(visible(&ps1).ends_with(&format!("{} ", t.char)), "{name}: {:?}", visible(&ps1));
            assert!(!ps1.contains("sub$line"), "{name}: a $ in the path is escaped");
        }
        let names = names();
        assert!(THEMES.iter().all(|(t, _)| names.iter().any(|n| n == t)) && names.last().map(String::as_str) == Some("shell"));
    }

    #[test]
    fn segments_say_what_they_must_and_nothing_more() {
        let t = theme("ribbon").unwrap();
        let text = visible(&render(&t, &context()));
        assert!(text.contains(" ~/g/sub$line ") && text.contains(" main ") && text.contains(" 3.2s "), "{text:?}");
        assert!(!text.contains('✘'), "no status when it went well");
        let failed = visible(&render(&t, &Context { status: 2, duration_ms: Some(100), ..context() }));
        assert!(failed.contains("✘ 2") && !failed.contains("0.1s"), "{failed:?}");
        let two = visible(&render(&theme("line").unwrap(), &context()));
        assert!(two.starts_with("╭─ ~/git/sub$line · main · 3.2s · 09:05\n╰─❯ "), "{two:?}");
        assert_eq!(visible(&render(&theme("minimal").unwrap(), &context())), "sub$line › ");
    }

    #[test]
    fn the_branch_is_read_from_gits_files() {
        let dir = std::env::temp_dir().join(format!("st-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/feature/x\n").unwrap();
        assert_eq!(git_branch(&dir.join("a/b")).as_deref(), Some("feature/x"));
        std::fs::write(dir.join(".git/HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(git_branch(&dir).as_deref(), Some("0123456"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
