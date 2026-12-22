//! A web offer is plain text and a short OSC 8 link. Only the local command
//! writes the cache. Terminal output cannot name a file for the window to read.

pub mod grab;
mod reply;
pub use reply::Question;

use std::{
    fs,
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use subline_terminal_proto as proto;

const MAX: u64 = 8 * 1024 * 1024;
const LIFE: Duration = Duration::from_secs(7 * 86400);

/// A live address or one frozen HTML document with no neighbouring assets.
pub enum Page {
    Address(String),
    Snapshot(PathBuf),
    Question(Question),
}

fn directory() -> io::Result<PathBuf> {
    let dir = proto::paths::local_socket_path().with_file_name("web");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&dir)?;
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() {
        return Err(io::Error::other("invalid web cache"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // Safety: geteuid takes no arguments and has no preconditions.
        if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
            return Err(io::Error::other("web cache must be private"));
        }
    }
    Ok(dir)
}

fn fresh(meta: &fs::Metadata) -> bool {
    meta.is_file() && meta.len() <= MAX && meta.modified().is_ok_and(|time| time.elapsed().unwrap_or_default() < LIFE)
}

/// Only an active waiter holds a shared lock. This also handles an interrupt
/// which ends the process without running its destructors.
fn waiting(path: &Path) -> bool {
    fs::File::options().read(true).write(true).open(path).is_ok_and(|file| matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock)))
}

fn request(dir: &Path, title: &str, body: &str) -> io::Result<(tempfile::NamedTempFile, String)> {
    prune(dir, 0)?;
    let mut file = tempfile::Builder::new().prefix("").rand_bytes(24).suffix(".wait").tempfile_in(dir)?;
    writeln!(file, "{}", title.chars().take(512).collect::<String>())?;
    file.write_all(body.as_bytes())?;
    file.as_file().lock_shared()?;
    let link = format!("slt-web:{}", file.path().file_name().unwrap().to_string_lossy());
    Ok((file, link))
}

/// Prune only our own files, keeping room for the next offer.
fn prune(dir: &Path, size: u64) -> io::Result<()> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // An interrupt or a race with expiry can leave an answer without
        // its reader. Never turn these private files into clickable links.
        if let Some(key) = name.strip_suffix(".auto") {
            if proto::web_key(&format!("slt-web:{key}")) == Some(key) && !recent(&entry.path()) {
                let _ = fs::remove_file(entry.path());
            }
        } else if let Some(id) = name.strip_suffix(".answer") {
            let request = format!("{id}.wait");
            if proto::web_key(&format!("slt-web:{request}")) == Some(request.as_str())
                && !waiting(&dir.join(request))
                && entry.file_type().is_ok_and(|kind| kind.is_file())
            {
                let _ = fs::remove_file(entry.path());
            }
        } else if proto::web_key(&format!("slt-web:{name}")).is_some()
            && let Ok(meta) = entry.path().symlink_metadata()
            && meta.is_file()
        {
            if entry.path().extension().is_some_and(|ext| ext == "wait") {
                if !waiting(&entry.path()) && meta.modified()?.elapsed().unwrap_or_default() > Duration::from_secs(60) {
                    let _ = fs::remove_file(entry.path());
                }
            } else {
                entries.push((meta.modified()?, entry.path(), meta));
            }
        }
    }
    entries.sort_unstable_by_key(|item| std::cmp::Reverse(item.0));
    let mut bytes = size;
    for (index, (_, path, meta)) in entries.into_iter().enumerate() {
        if index >= 127 || !fresh(&meta) || bytes + meta.len() > 64 * 1024 * 1024 {
            let _ = fs::remove_file(path);
        } else {
            bytes += meta.len();
        }
    }
    Ok(())
}

fn save(dir: &Path, body: &str, address: bool) -> io::Result<String> {
    prune(dir, body.len() as u64)?;
    let mut file = tempfile::Builder::new().prefix("").rand_bytes(24).suffix(if address { ".url" } else { ".html" }).tempfile_in(dir)?;
    file.write_all(body.as_bytes())?;
    let (_, path) = file.keep()?;
    Ok(format!("slt-web:{}", path.file_name().unwrap().to_string_lossy()))
}

fn address(text: &str) -> bool {
    !text.contains('\\')
        && !text.chars().any(|c| c.is_control() || c.is_whitespace())
        && text.parse::<http::Uri>().is_ok_and(|uri| {
            matches!(uri.scheme_str(), Some("https" | "http"))
                && uri.host().is_some_and(|h| !h.is_empty())
                && uri.authority().is_some_and(|a| !a.as_str().contains('@'))
        })
}

/// A remote session has its own unrelated cache.
pub fn resolve(link: &str) -> Result<Page, String> {
    if proto::remote::host().is_some() {
        return Err("Web preview is on another machine".into());
    }
    read(&directory().map_err(|e| e.to_string())?, link).ok_or_else(|| "Web preview expired or unavailable here".into())
}

fn read(dir: &Path, link: &str) -> Option<Page> {
    let key = proto::web_key(link)?;
    let path = dir.join(key);
    let meta = path.symlink_metadata().ok()?;
    if key.ends_with(".wait") {
        if !meta.is_file() || meta.len() > MAX + 2049 || !waiting(&path) {
            return None;
        }
        return Question::open(path).ok().map(Page::Question);
    } else if !fresh(&meta) {
        return None;
    }
    if key.ends_with(".html") {
        return Some(Page::Snapshot(path));
    }
    let url = fs::read_to_string(path).ok()?;
    address(&url).then_some(Page::Address(url))
}

fn html(mut input: impl Read) -> io::Result<String> {
    let mut body = String::new();
    input.by_ref().take(MAX + 1).read_to_string(&mut body)?;
    if body.is_empty() || body.len() as u64 > MAX {
        return Err(io::Error::other("expected 1 byte to 8 MiB of UTF-8 HTML"));
    }
    Ok(body)
}

fn label(text: &str) -> String {
    text.chars().map(|c| if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { ' ' } else { c }).collect()
}

pub enum Mode {
    Preview,
    Link,
    Wait(Duration),
}

/// A static text preview also works in a log, where there is no button to press.
pub fn offer(source: &str, title: Option<&str>, summary: Option<&str>, rows: Option<usize>, mode: Mode) -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(source);
    let live = address(source);
    let (body, name) = if live {
        if source.len() > 8192 {
            return Err("URL too long".into());
        }
        (source.to_owned(), source)
    } else if source == "-" {
        (html(io::stdin().lock())?, "HTML from stdin")
    } else if !source.contains("://") && path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["html", "htm"].iter().any(|s| e.eq_ignore_ascii_case(s))) {
        (html(fs::File::open(path)?)?, source)
    } else {
        return Err("expected an HTTP(S) URL, .html or .htm file, or -".into());
    };
    let title = label(title.unwrap_or(if live { "Live page" } else { "HTML snapshot" }));
    if let Mode::Link = mode {
        println!("{}", save(&directory()?, &body, live)?);
        return Ok(());
    }
    if let Mode::Wait(timeout) = mode {
        if live || proto::remote::host().is_some() {
            return Err("--wait needs local HTML".into());
        }
        return respond(&title, summary, name, &body, rows, timeout);
    }
    let mut out = io::stdout().lock();
    let link = out.is_terminal().then(|| save(&directory()?, &body, live)).transpose()?;
    present(&mut out, link.as_deref(), &title, summary, name, rows)?;
    Ok(())
}

fn present(mut out: impl Write, link: Option<&str>, title: &str, summary: Option<&str>, name: &str, rows: Option<usize>) -> io::Result<()> {
    if let (Some(link), Some(height)) = (link, rows) {
        let anchor = if height == 0 { format!("{link}#inline") } else { format!("{link}#inline/{height}") };
        if let Some(key) = proto::web_key(&anchor).filter(|key| !key.ends_with(".url"))
            && proto::remote::host().is_none()
            && proto::env::own_session().is_some()
            && let Ok(dir) = directory()
        {
            let _ = fs::write(dir.join(format!("{key}.auto")), &anchor);
        }
        return inline_row(&mut out, &anchor, title, summary, name, caption_width(link.ends_with(".wait")));
    }
    if let (Some(link), None) = (link, rows) {
        writeln!(out, "\x1b]8;;{link}\x1b\\\x1b[1;30;106m Open web \x1b[0m\x1b]8;;\x1b\\  {title}")?;
    } else {
        writeln!(out, "Web  {title}")?;
    }
    if let Some(text) = summary {
        writeln!(out, "  {}", label(text))?;
    }
    writeln!(out, "  {}", label(name))?;
    Ok(())
}

/// The outer document owns the submit controls. The page has an opaque origin
/// and receives neither the reply token nor access to the outer document.
fn shell(title: &str, body: &str) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    include_str!("web/review.html").replace("@@TITLE@@", &STANDARD.encode(title)).replace("@@BODY@@", &STANDARD.encode(body))
}

fn respond(title: &str, summary: Option<&str>, name: &str, body: &str, rows: Option<usize>, timeout: Duration) -> Result<(), Box<dyn std::error::Error>> {
    let dir = directory()?;
    let (file, link) = request(&dir, title, body)?;
    let _answer = tempfile::TempPath::try_from_path(file.path().with_extension("answer"))?;
    let mut out = io::stderr().lock();
    let id = proto::env::own_session();
    let _pending = if out.is_terminal() {
        present(&mut out, Some(&link), title, summary, name, rows)?;
        out.flush()?;
        id.and_then(|id| proto::web_wait::publish(&dir, id, &link).ok())
    } else if let Some(id) = id {
        Some(proto::web_wait::publish(&dir, id, &link)?)
    } else {
        return Err("--wait needs a subline-terminal session or a terminal on stderr".into());
    };
    drop(out);
    let result = reply::wait(file.path(), timeout)?.ok_or("response cancelled")?;
    println!("{result}");
    Ok(())
}

/// A one-shot offer from the local command, never a trigger in saved scrollback.
fn recent(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| {
        m.is_file() && m.len() <= 64 && m.modified().and_then(|t| t.elapsed().map_err(io::Error::other)).is_ok_and(|t| t < Duration::from_secs(10))
    })
}

fn claim(dir: &Path, link: &str) -> Option<()> {
    let key = proto::web_key(link)?;
    if key.ends_with(".url") || proto::inline_height(link.split_once('#')?.1).is_none() {
        return None;
    }
    let path = dir.join(format!("{key}.auto"));
    if !recent(&path) || fs::read_to_string(&path).ok()? != link {
        return None;
    }
    fs::remove_file(path).ok()
}

/// Only a visible, newly issued local anchor can open a document without a click.
pub fn automatic(view: &mut subline_terminal_core::view::View) -> Option<String> {
    let link = view.take_inline_offer()?;
    claim(&directory().ok()?, &link)?;
    Some(link)
}

fn caption_width(question: bool) -> usize {
    #[cfg(unix)]
    {
        let fd = if question { libc::STDERR_FILENO } else { libc::STDOUT_FILENO };
        // Safety: TIOCGWINSZ writes only to the provided winsize.
        let mut size = unsafe { std::mem::zeroed::<libc::winsize>() };
        // Safety: the terminal descriptor remains open and size is writable.
        if unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut size) } == 0 && size.ws_col > 0 {
            return usize::from(size.ws_col).saturating_sub(8).min(48);
        }
    }
    #[cfg(not(unix))]
    let _ = question;
    48
}

fn inline_row(out: &mut impl Write, link: &str, title: &str, summary: Option<&str>, name: &str, limit: usize) -> io::Result<()> {
    use unicode_width::UnicodeWidthChar;
    let detail = label(summary.unwrap_or(name));
    let mut width = 0;
    let caption: String = format!("{title}  ·  {detail}")
        .chars()
        .take_while(|c| {
            width += c.width().unwrap_or(0);
            width <= limit
        })
        .collect();
    writeln!(out, "\x1b]8;;{link}\x1b\\\x1b[1;36m▸ Web  {caption}\x1b[0m\x1b]8;;\x1b\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_survives_cache_pressure_only_while_the_command_lives() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (file, link) = request(dir, "pick", "<b>choose</b>").unwrap();
        prune(dir, 64 * 1024 * 1024).unwrap();
        assert!(matches!(read(dir, &link), Some(Page::Question(_))));
        let (owner, _) = file.keep().unwrap();
        drop(owner);
        assert!(read(dir, &link).is_none());
    }

    #[test]
    fn pruning_recovers_only_abandoned_answers() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (file, link) = request(dir, "title", "body").unwrap();
        let answer = file.path().with_extension("answer");
        let unrelated = dir.join("unrelated.answer");
        fs::write(&answer, "null").unwrap();
        fs::write(&unrelated, "").unwrap();
        assert!(read(dir, &link.replace(".wait", ".answer")).is_none());
        prune(dir, 0).unwrap();
        assert!(answer.exists());
        drop(file);
        prune(dir, 0).unwrap();
        assert!(!answer.exists());
        assert!(unrelated.exists());
    }

    #[test]
    fn a_document_cannot_supply_the_outer_controls() {
        let page = shell("</strong>@", "</script><p>rogue");
        assert!(!page.contains("rogue"));
        assert!(!page.contains("</strong>@"));
        assert!(page.contains("sandbox=\"allow-scripts\""));
        assert!(page.contains("<base href=\"about:blank\">"));
        assert!(!page.contains("@@BODY@@"));
    }

    #[test]
    fn an_inline_offer_is_one_line_and_can_only_open_automatically_once() {
        let link = "slt-web:abcdefghijklmnopqrstuvwx.html#inline/16";
        let mut out = Vec::new();
        inline_row(&mut out, link, "Cover", None, "one\ntwo", 48).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert_eq!(output.lines().count(), 1);
        assert!(output.contains("▸ Web  Cover  ·  one two"));
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("abcdefghijklmnopqrstuvwx.html.auto");
        assert!(claim(dir.path(), link).is_none());
        fs::write(marker, link).unwrap();
        assert!(claim(dir.path(), &link.replace("16", "17")).is_none());
        assert!(claim(dir.path(), link).is_some());
        assert!(claim(dir.path(), link).is_none());
    }

    #[test]
    fn cache_keys_resolve_only_to_private_offers() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let url = "https://example.org:443/a@b?q=1#two";
        let key = save(dir, url, true).unwrap();
        assert!(matches!(read(dir,&key),Some(Page::Address(value)) if value == url));
        let file = save(dir, "<b>hello</b>", false).unwrap();
        let Some(Page::Snapshot(path)) = read(dir, &file) else { panic!() };
        assert_eq!(fs::read_to_string(&path).unwrap(), "<b>hello</b>");
        for bad in
            ["slt-web:../outside.html", "slt-web:abcdefghijklmnopqrstuvwx.exe", "slt-web:file:///etc/passwd", "slt-web:abcdefghijklmnopqrstuvwx.html\x07"]
        {
            assert!(proto::web_key(bad).is_none());
        }
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "https://a@b", "https://a\n", "http://", "mailto:a@b", "https://a\\b"] {
            assert!(read(dir, &save(dir, bad, true).unwrap()).is_none(), "{bad:?}");
        }
        fs::File::open(&path).unwrap().set_modified(std::time::SystemTime::UNIX_EPOCH).unwrap();
        assert!(read(dir, &file).is_none());
        prune(dir, 0).unwrap();
        assert!(!path.exists());
        assert!(read(dir, &key).is_some());
    }

    #[test]
    fn cache_pruning_keeps_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("other.html");
        fs::write(&other, "").unwrap();
        let link = save(dir.path(), "snapshot", false).unwrap();
        prune(dir.path(), 64 * 1024 * 1024).unwrap();
        assert!(other.exists());
        assert!(read(dir.path(), &link).is_none());
    }

    #[test]
    fn web_input_is_bounded_and_labels_cannot_write_escapes() {
        assert!(html(io::repeat(b'a')).is_err());
        assert!(html(io::empty()).is_err());
        assert_eq!(label("a\x1b\x07\n\u{009b}\u{202e}b"), "a     b");
        assert!(address("http://[::1]:8000/report"));
    }
}
