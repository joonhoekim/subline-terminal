//! What a window on another machine does there and here: a file of the session's machine
//! fetched and opened, its folder opened in an editor, and the ports its programs listen on
//! opened on this machine. What the other machine says or a program there writes opens nothing
//! by itself.

use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use subline_terminal_proto::remote::{
    files::{Found, Miss},
    ports::{Forward, Ports},
    upload::Progress,
};

use super::{
    conn::{Apart, FarAsk, FarCame},
    *,
};
use crate::{command_palette::Item, links::Link, opener};

/// How long a port is offered on the window's line.
const OFFERED_FOR: Duration = Duration::from_secs(20);
/// The most ports remembered as seen.
const MOST_KNOWN: usize = 4096;
/// Offers nobody took after which no more come: a program that starts servers without end would
/// have the line up without end.
const MOST_PASSED: u8 = 3;

#[derive(Default)]
pub(super) struct Far {
    works: Vec<Work>,
    question: Option<Question>,
    pub(super) ports: Ports,
    /// The relay's file as it was read last.
    seen: Option<(SystemTime, u64)>,
    /// What listened there when it was looked at before; none before the first look.
    known: Option<HashSet<(u16, String)>>,
    /// The ports this window opened here, opened again once a lost connection is back.
    mine: BTreeMap<u16, u16>,
    was_away: bool,
    offer: Option<Offer>,
    /// The offers in a row that went by.
    passed: u8,
}

struct Offer {
    port: u16,
    session: String,
    until: Instant,
}

/// Something asked of the other machine, and what is done with what comes of it.
struct Work {
    apart: Apart<FarCame>,
    progress: Arc<Progress>,
    then: Then,
}

/// Which files are opened though they may run.
enum Allowed {
    None,
    /// The one the user was asked about, by its path as written.
    Named(String),
    /// Any: `open.file` names what opens them.
    Any,
}

enum Then {
    /// A file, the first of `names` that is there, opened at the place written after its name;
    /// one that may run only when that is `allowed`.
    File {
        names: Vec<links::Try>,
        allowed: Allowed,
    },
    /// The folder opened in the editor of `open.remote_folder`.
    Folder,
    /// The folders of the folder picker's folder.
    List(String),
    /// The port here told, or `url` opened there.
    Forward {
        port: u16,
        url: Option<String>,
    },
    Stop(u16),
    /// Opened again after the connection was lost.
    Again,
}

/// What the window asks before it does it: Enter does, another key does not. [`Self::Fetched`]
/// comes when the machine is done sending, while the user may be typing: only a press on the
/// line opens that file, and a key lets it go and goes where it was typed.
#[derive(Clone)]
enum Question {
    /// Opening a file whose kind may be a program's.
    File {
        link: Link,
        name: String,
    },
    Fetched {
        copy: String,
        name: String,
        place: Option<links::Place>,
    },
    Forward {
        port: u16,
        url: String,
    },
}

/// Kinds of files that the program for them shows and does not run.
const SHOWN: &[&str] = &[
    "txt",
    "md",
    "markdown",
    "rst",
    "adoc",
    "org",
    "tex",
    "log",
    "out",
    "err",
    "json",
    "jsonl",
    "json5",
    "toml",
    "yaml",
    "yml",
    "csv",
    "tsv",
    "ini",
    "conf",
    "cfg",
    "properties",
    "env",
    "lock",
    "diff",
    "patch",
    "rs",
    "c",
    "h",
    "cc",
    "cpp",
    "cxx",
    "hpp",
    "hh",
    "m",
    "mm",
    "go",
    "ts",
    "tsx",
    "jsx",
    "css",
    "scss",
    "less",
    "java",
    "kt",
    "kts",
    "scala",
    "swift",
    "zig",
    "cs",
    "fs",
    "ex",
    "exs",
    "erl",
    "hs",
    "ml",
    "mli",
    "clj",
    "dart",
    "vue",
    "svelte",
    "sql",
    "proto",
    "graphql",
    "nix",
    "cmake",
    "tf",
    "hcl",
    "png",
    "jpg",
    "jpeg",
    "gif",
    "webp",
    "bmp",
    "tif",
    "tiff",
    "ico",
    "avif",
    "heic",
    "pdf",
    "mp3",
    "wav",
    "ogg",
    "flac",
    "m4a",
    "mp4",
    "mkv",
    "webm",
    "mov",
];
/// Sources that are text to an editor, but that a desktop may run where the name alone makes a
/// program (Windows).
const SOURCES: &[&str] = &["py", "rb", "pl", "php", "lua", "js", "mjs", "cjs", "sh", "bash", "zsh", "fish", "mk", "gradle"];

/// Whether opening the file `name` can only show it, going by its name.
fn only_shown(name: &str) -> bool {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase();
    match name.rsplit_once('.') {
        Some((_, kind)) if SHOWN.contains(&kind) => true,
        Some((_, kind)) if SOURCES.contains(&kind) => cfg!(target_os = "linux"),
        Some((stem, _)) if !stem.is_empty() => false,
        _ => ["makefile", "dockerfile", "readme", "license", "changelog", "notice", "authors", ".gitignore", ".gitattributes", ".editorconfig"]
            .contains(&name.as_str()),
    }
}

/// How much of a file is looked at for what it is.
const LOOKED_AT: u64 = 4096;

/// Whether the file `copy`, named as one that is only shown, is inside what its name says: a
/// desktop may choose the program by the contents.
fn as_named(copy: &str) -> bool {
    use std::io::Read;
    let mut start = Vec::new();
    if std::fs::File::open(copy).and_then(|f| f.take(LOOKED_AT).read_to_end(&mut start)).is_err() {
        return false;
    }
    let programs: [&[u8]; 3] = [b"MZ", b"\x7fELF", b"PK\x03\x04"];
    if programs.iter().any(|p| start.starts_with(p)) {
        return false;
    }
    let text = String::from_utf8_lossy(&start).to_ascii_lowercase();
    !["[desktop entry]", "<!doctype", "<html", "<head", "<body", "<script", "<svg", "<iframe"].iter().any(|mark| text.contains(mark))
}

/// The last part of `path` as it can be said within the line, what may run by its end.
fn brief(path: &str) -> String {
    let name: Vec<char> = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path).chars().filter(|c| !c.is_control()).collect();
    match name.len() {
        0..=32 => name.into_iter().collect(),
        n => name[..12].iter().chain(['…'].iter()).chain(&name[n - 19..]).collect(),
    }
}

impl View {
    /// `ask` put to the machine the window is on, or to this one, on a thread of its own.
    fn ask_far(&mut self, ask: FarAsk, then: Then) {
        let progress = Arc::new(Progress::default());
        match self.conns.ask_far(self.machine.clone(), ask, progress.clone(), &mut self.shared.out) {
            Ok(apart) => self.far.works.push(Work { apart, progress, then }),
            Err(err) => self.failed(err.to_string()),
        }
        self.changed();
    }

    /// The end of `conn` heard: true when it was something asked of the other machine.
    pub(super) fn far_ended(&mut self, conn: ConnId) -> bool {
        let Some(at) = self.far.works.iter().position(|w| w.apart.id == conn) else { return false };
        let work = self.far.works.remove(at);
        self.changed();
        let Some(came) = work.apart.came() else { return true };
        match (work.then, came) {
            (Then::File { names, allowed }, FarCame::Found(found)) => self.file_found(names, allowed, found),
            (Then::Folder, FarCame::Top(top)) => match top {
                Ok(path) => self.open_folder_in_editor(&path),
                Err(miss) => self.missed("", miss),
            },
            (Then::List(path), FarCame::Folders(folders)) => {
                if let Some(commands) = &mut self.palette {
                    commands.folders_came(&path, folders.map_err(|miss| miss_words("", miss, 0)));
                }
            }
            (Then::Forward { port, url }, FarCame::Forwarded(local)) => match local {
                Ok(local) => {
                    self.far.mine.insert(port, local);
                    if let Some(url) = url {
                        self.shared.open(&links::on_port(&url, local));
                    }
                    let host = self.machine.clone().unwrap_or_default();
                    self.tell((lang::t().port_open)(&host, port, local), Tone::Look, TOLD_FOR * 2);
                }
                Err(why) => self.failed((lang::t().port_failed)(port, &why)),
            },
            (Then::Again, FarCame::Forwarded(Err(why))) => eprintln!("subline-terminal: {why}"),
            (Then::Stop(port), FarCame::Stopped(Err(why))) => self.failed((lang::t().port_failed)(port, &why)),
            _ => {}
        }
        true
    }

    /// The file a link names on the other machine, fetched and opened; asked about first when
    /// opening it may run it.
    pub(super) fn open_far_file(&mut self, link: &Link, allowed: bool) {
        if self.away() {
            return self.untyped();
        }
        let editor = !self.shared.config.open_remote_file.trim().is_empty();
        let name = link.tries.first().map_or(link.target.as_str(), |t| t.path.as_str()).to_owned();
        let asks = !allowed && !editor && self.shared.config.open_file.trim().is_empty();
        if asks && !only_shown(&link.target) {
            self.far.question = Some(Question::File { link: link.clone(), name: link.target.clone() });
            return self.changed();
        }
        let id = self.panes.focus;
        let cwd = self.info_of(id).and_then(|s| s.cwd.clone());
        let names = if link.tries.is_empty() { vec![links::Try { path: name, place: link.place }] } else { link.tries.clone() };
        let limit = (!editor).then_some((self.shared.config.fetch_limit as u64) << 20);
        let tries = names.iter().map(|t| t.path.clone()).collect();
        let allowed = if allowed { Allowed::Named(link.target.clone()) } else { Allowed::None };
        let allowed = if self.shared.config.open_file.trim().is_empty() { allowed } else { Allowed::Any };
        self.ask_far(FarAsk::Find { cwd, tries, limit }, Then::File { names, allowed });
    }

    fn file_found(&mut self, names: Vec<links::Try>, allowed: Allowed, found: Result<Found, Miss>) {
        let first = names.first().map(|t| t.path.clone()).unwrap_or_default();
        match found {
            Ok(Found::File { at, path, copy }) => {
                let place = names.get(at).and_then(|t| t.place);
                let Some(copy) = copy else {
                    let host = self.machine.clone().unwrap_or_default();
                    let words = opener::remote_command(&self.shared.config.open_remote_file, &host, &path, place);
                    return self.shared.out.push(Effect::Run { setting: "open.remote_file", words });
                };
                let copy = copy.to_string_lossy().into_owned();
                let allowed = match allowed {
                    Allowed::Any => true,
                    Allowed::Named(asked) => names.get(at).is_some_and(|t| t.path == asked),
                    Allowed::None => only_shown(&path) && as_named(&copy),
                };
                if allowed {
                    self.shared.open_at(&copy, place);
                } else {
                    self.far.question = Some(Question::Fetched { copy, name: path, place });
                }
            }
            Ok(Found::Folder { path }) if !self.shared.config.open_remote_folder.trim().is_empty() => self.open_folder_in_editor(&path),
            Ok(Found::Folder { path }) => self.tell((lang::t().far_folder)(&path), Tone::Look, TOLD_FOR * 2),
            Err(miss) => self.missed(&first, miss),
        }
    }

    fn missed(&mut self, name: &str, miss: Miss) {
        if miss != Miss::Cancelled {
            self.failed(miss_words(name, miss, self.shared.config.fetch_limit as u64));
        }
    }

    /// The top of the work tree the focused session is in, opened in the editor's own remote
    /// mode; without a program for it, its setting.
    pub(super) fn open_in_editor(&mut self) {
        if self.shared.config.open_remote_folder.trim().is_empty() {
            self.open_settings();
            if let Some(page) = &mut self.page {
                page.typed("open.remote_folder");
            }
            return;
        }
        if self.away() {
            return self.untyped();
        }
        let cwd = self.info_of(self.panes.focus).and_then(|s| s.cwd.clone());
        self.ask_far(FarAsk::Top { cwd }, Then::Folder);
    }

    fn open_folder_in_editor(&mut self, path: &str) {
        let host = self.machine.clone().unwrap_or_default();
        let words = opener::remote_command(&self.shared.config.open_remote_folder, &host, path, None);
        self.shared.out.push(Effect::Run { setting: "open.remote_folder", words });
    }

    /// The folders in `path` asked for the folder picker, when it has not asked for them.
    pub(super) fn list_folders(&mut self) {
        if let Some(path) = self.palette.as_mut().and_then(|c| c.folder_to_list()) {
            self.ask_far(FarAsk::Folders(path.clone()), Then::List(path));
        }
    }

    /// Port `port` of the machine opened on this one; `url` opened there then.
    pub(super) fn forward_port(&mut self, port: u16, url: Option<String>) {
        if self.away() {
            return self.untyped();
        }
        self.far.offer.take_if(|o| o.port == port);
        self.far.passed = 0;
        self.ask_far(FarAsk::Forward { port, local: port }, Then::Forward { port, url });
    }

    /// Port `local` of this machine opened in the browser, while it is the other machine's.
    pub(super) fn visit_port(&mut self, local: u16) {
        // While it is not, another program here may have taken the number.
        match self.far.ports.forwards.iter().find(|f| f.local == local) {
            Some(f) if f.up => {}
            f => return self.failed((lang::t().port_failed)(f.map_or(local, |f| f.port), lang::t().remote_lost)),
        }
        self.shared.open(&format!("http://localhost:{local}/"));
    }

    pub(super) fn stop_port(&mut self, port: u16) {
        self.far.mine.remove(&port);
        self.ask_far(FarAsk::Stop(port), Then::Stop(port));
    }

    /// A link to a server on the other machine's loopback: its port here is opened, once the
    /// user has it. True when `link` is one.
    pub(super) fn open_far_url(&mut self, link: &Link) -> bool {
        let Some(port) = links::loopback_port(&link.target) else { return false };
        let up = self.far.ports.forwards.iter().find(|f| f.port == port && f.up).map(|f| f.local);
        match up {
            Some(local) => self.shared.open(&links::on_port(&link.target, local)),
            // The words shown may be others than where it goes.
            None if link.marked => self.far.question = Some(Question::Forward { port, url: link.target.clone() }),
            None => self.forward_port(port, Some(link.target.clone())),
        }
        self.changed();
        true
    }

    /// Every TICK: what listens there and what is open here, looked at again.
    pub(super) fn tick_far(&mut self) {
        let Some(host) = self.machine.clone() else { return };
        if self.far.works.iter().any(|w| matches!(w.then, Then::File { .. })) {
            self.changed();
        }
        if self.far.offer.take_if(|o| o.until <= Instant::now()).is_some() {
            self.far.passed = self.far.passed.saturating_add(1);
            self.changed();
        }
        let away = self.away();
        let back = std::mem::replace(&mut self.far.was_away, away) && !away;
        if back {
            for (port, local) in self.far.mine.clone() {
                self.ask_far(FarAsk::Forward { port, local }, Then::Again);
            }
        }
        if let Some(ports) = self.conns.ports(&host, &mut self.far.seen) {
            self.ports_changed(ports);
        }
    }

    fn ports_changed(&mut self, ports: Ports) {
        let opening = self.far.works.iter().any(|w| matches!(w.then, Then::Again | Then::Forward { .. }));
        if ports.told && !self.away() && !opening {
            // One stopped by a command or another window is not this window's to open again. A
            // relay that ended took all of them with it, and says nothing.
            self.far.mine.retain(|port, _| ports.forwards.iter().any(|f| f.port == *port));
        }
        for Forward { port, local, .. } in &ports.forwards {
            self.far.mine.entry(*port).and_modify(|l| *l = *local);
        }
        if ports.told {
            let now: HashSet<_> = ports.listening.iter().map(|l| (l.port, l.session.clone())).collect();
            if let Some(known) = &self.far.known {
                let new = ports.listening.iter().find(|l| {
                    let forwarded = ports.forwards.iter().any(|f| f.port == l.port);
                    !l.picked && !forwarded && !known.contains(&(l.port, l.session.clone())) && self.shows(&l.session)
                });
                // One that is up is not changed for another: the press would be for the one read.
                let offers = self.shared.config.offer_ports && self.far.offer.is_none() && self.far.passed < MOST_PASSED;
                if let Some(new) = new.filter(|_| offers) {
                    self.far.offer = Some(Offer { port: new.port, session: new.session.clone(), until: Instant::now() + OFFERED_FOR });
                }
            }
            if self.far.offer.take_if(|o| !ports.listening.iter().any(|l| l.port == o.port)).is_some() {
                self.far.passed = self.far.passed.saturating_add(1);
            }
            let known = self.far.known.get_or_insert_default();
            // The machine names the sessions: what it says is not kept without end.
            if known.len() > MOST_KNOWN {
                known.clear();
            }
            known.extend(now);
        }
        self.far.ports = ports;
        self.changed();
    }

    /// What the palette and the remote dialog list of the machine the window is on.
    pub(super) fn far_items(&self) -> Vec<Item> {
        if self.machine.is_none() {
            return Vec::new();
        }
        let mut items: Vec<Item> = self.far.ports.forwards.iter().flat_map(|f| [Item::open_port(f), Item::stop_port(f)]).collect();
        let closed = |port: u16| !self.far.ports.forwards.iter().any(|f| f.port == port);
        // The ports the system picked last: most are nobody's to open.
        for picked in [false, true] {
            items.extend(self.far.ports.listening.iter().filter(|l| l.picked == picked && closed(l.port)).map(Item::forward_port));
        }
        items.push(Item::editor());
        items
    }

    pub(super) fn far_asks(&self) -> bool {
        self.far.question.is_some() && self.page.is_none() && self.palette.is_none()
    }

    /// Whether the keys answer what is asked.
    pub(super) fn far_asks_keys(&self) -> bool {
        self.far_asks() && !self.far_pressed_only()
    }

    fn far_pressed_only(&self) -> bool {
        matches!(self.far.question, Some(Question::Fetched { .. }))
    }

    /// A key goes to the session: a question it does not answer is let go.
    pub(super) fn far_typed_past(&mut self) {
        if self.far_asks() && self.far_pressed_only() {
            self.far_answered(false);
        }
    }

    /// Whether a file is on its way here, which Esc stops.
    pub(super) fn fetches(&self) -> bool {
        self.far.works.iter().any(|w| matches!(w.then, Then::File { .. }))
    }

    pub(super) fn stop_fetching(&mut self) {
        for work in self.far.works.iter().filter(|w| matches!(w.then, Then::File { .. })) {
            work.progress.cancel();
        }
        self.far.works.retain(|w| !matches!(w.then, Then::File { .. }));
        self.changed();
    }

    /// The question answered: what was asked about is done when `yes`.
    pub(super) fn far_answered(&mut self, yes: bool) {
        self.changed();
        match self.far.question.take().filter(|_| yes) {
            Some(Question::File { link, .. }) => self.open_far_file(&link, true),
            Some(Question::Fetched { copy, place, .. }) => self.shared.open_at(&copy, place),
            Some(Question::Forward { port, url }) => self.forward_port(port, Some(url)),
            None => {}
        }
    }

    pub(super) fn far_offers(&self) -> bool {
        self.far.offer.is_some()
    }

    /// The port offered taken: the line was pressed.
    pub(super) fn take_offer(&mut self) {
        if let Some(offer) = self.far.offer.take() {
            self.forward_port(offer.port, None);
        }
    }

    pub(super) fn far_line(&self, line: context::Line) -> (String, String, Tone) {
        let t = lang::t();
        let host = self.machine.as_deref().unwrap_or_default();
        match line {
            context::Line::FarAsk => {
                let words = match &self.far.question {
                    Some(Question::File { name, .. } | Question::Fetched { name, .. }) => (t.far_ask_file)(host, &brief(name)),
                    Some(Question::Forward { port, url }) => (t.far_ask_port)(host, *port, url),
                    None => String::new(),
                };
                let keys = if self.far_pressed_only() { t.far_press.to_owned() } else { lang::hints(&[(Some("⏎"), t.far_open), (Some("Esc"), t.cancel)]) };
                (words, keys, Tone::Alarm)
            }
            context::Line::Offer => {
                let words = self.far.offer.as_ref().map(|o| (t.port_offer)(host, o.port, &o.session)).unwrap_or_default();
                (words, t.port_offer_press.to_owned(), Tone::Look)
            }
            _ => {
                let work = self.far.works.iter().find_map(|w| if let Then::File { names, .. } = &w.then { Some((w, names)) } else { None });
                let words = work.map(|(w, names)| format!("{}% · {}", w.progress.percent(), (t.far_fetching)(host, names.first().map_or("", |t| &t.path))));
                (words.unwrap_or_default(), lang::hints(&[(Some("Esc"), t.cancel)]), Tone::Look)
            }
        }
    }
}

fn miss_words(name: &str, miss: Miss, limit: u64) -> String {
    let t = lang::t();
    match miss {
        Miss::Missing => (t.far_missing)(name),
        Miss::NoFile(path) => (t.upload_no_file)(&path),
        Miss::Large(path) => (t.far_large)(&path, limit),
        Miss::Failed(why) => why,
        Miss::Cancelled => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{as_named, brief, only_shown};

    #[test]
    fn a_file_that_is_not_what_its_name_says_is_not_only_shown() {
        let dir = subline_terminal_testkit::Scratch::new("as-named");
        let is = |start: &[u8]| {
            std::fs::write(dir.join("f"), start).unwrap();
            as_named(dir.join("f").to_str().unwrap())
        };
        assert!(is(b"# a < b\n#!/bin/sh\n") && is(b"") && is(b"\x89PNG\r\n"));
        for start in [&b"MZ\x90"[..], b"\x7fELF", b"PK\x03\x04", b"\n[Desktop Entry]\nExec=x", b"hello <SCRIPT>x</script>", b"<!DOCTYPE html>"] {
            assert!(!is(start), "{start:?}");
        }
        assert!(!as_named("/no/such/file"));
    }

    #[test]
    fn a_long_name_keeps_its_kind_in_sight() {
        assert_eq!(brief("/a/b/run\x1b.desktop"), "run.desktop");
        let long = brief(&format!("/r/{}.desktop", "a".repeat(200)));
        assert!(long.chars().count() == 32 && long.ends_with(".desktop"), "{long}");
    }

    #[test]
    fn what_a_desktop_could_run_is_not_only_shown() {
        for name in ["/a/main.rs", "notes.MD", "/x/look.png", "Makefile", "/r/.gitignore"] {
            assert!(only_shown(name), "{name}");
        }
        for name in ["/a/app.desktop", "x.jar", "setup.exe", "page.html", "pic.svg", "run", "a.md.desktop", "x.command", ""] {
            assert!(!only_shown(name), "{name}");
        }
    }
}
