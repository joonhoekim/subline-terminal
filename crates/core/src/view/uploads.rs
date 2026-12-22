//! Files pasted into or dropped on a pane of another machine's session: copied there first,
//! and then their paths typed. What is typed meanwhile waits, so that it comes after them.

use std::{collections::VecDeque, sync::Arc};

use subline_terminal_proto::remote::upload::{Content, Progress, Trouble};

use super::{attachments::quoted, conn::Apart, *};

/// How much of what is typed waits for a copy, bytes.
const HELD: usize = 1 << 20;

/// Files pasted together.
struct Batch {
    files: Vec<Content>,
    /// The pictures among them, to show small once they are there: width, height, RGBA.
    pictures: Vec<(u32, u32, Vec<u8>)>,
}

enum Held {
    Input(Vec<u8>),
    Files(Batch),
}

/// A copy on its way for a pane. Let go of, it ends.
pub(super) struct Upload {
    work: Apart<Result<Vec<String>, Trouble>>,
    progress: Arc<Progress>,
    names: Vec<String>,
    pictures: Vec<(u32, u32, Vec<u8>)>,
    held: VecDeque<Held>,
    size: usize,
    /// Files before these were not copied: an Enter waiting would send a message without them.
    missing: bool,
}

impl Upload {
    pub(super) fn has_room(&self, input: usize) -> bool {
        self.size + input <= HELD
    }

    pub(super) fn holds_input(&self) -> bool {
        self.held.iter().any(|h| matches!(h, Held::Input(_)))
    }

    /// What was typed waits for the copy; dropped when far too much does.
    pub(super) fn hold(&mut self, input: Vec<u8>) {
        if self.has_room(input.len()) {
            self.size += input.len();
            self.held.push_back(Held::Input(input));
        }
    }

    pub(super) fn words(&self, host: &str) -> String {
        let t = lang::t();
        let at = self.progress.at();
        let name = self.names.get(at).map_or("", String::as_str);
        let name: String = name.chars().map(|c| if c.is_control() { '_' } else { c }).collect();
        let which = if self.names.len() > 1 { format!(" ({}/{})", at + 1, self.names.len()) } else { String::new() };
        let waits = if self.held.is_empty() { String::new() } else { format!(" · {}", t.upload_waits) };
        // The name may be long: what changes comes first.
        format!("{}%{which} · {}{waits}", self.progress.percent(), (t.uploading)(&name, host))
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

/// Whether `input` is Enter pressed, which sends what was typed.
fn is_enter(input: &[u8]) -> bool {
    !input.starts_with(b"\x1b[200~") && (input.contains(&b'\r') || input.starts_with(b"\x1b[13u") || input.starts_with(b"\x1b[13;"))
}

impl View {
    /// Whether files pasted or dropped here are copied to another machine first
    /// (`View::send_files`).
    pub fn on_another_machine(&self) -> bool {
        self.machine.is_some()
    }

    /// `files` pasted, or dropped at a surface point, on a window on another machine: they are
    /// copied there and their paths typed, in their order. `pictures` are shown small
    /// once they are there.
    pub fn send_files(&mut self, files: Vec<Content>, pictures: Vec<(u32, u32, Vec<u8>)>, drop_at: Option<(f64, f64)>) {
        if files.is_empty() || self.machine.is_none() || self.viewer.is_some() {
            return;
        }
        let id = match drop_at {
            Some(at) => {
                let Some(id) = self.screen_under(at) else { return };
                self.focus_pane(id);
                id
            }
            None => self.paste_to.take().map_or(self.panes.focus, |(id, _)| id),
        };
        if self.away() {
            return self.untyped();
        }
        let ready = self.pastes_to_session(id) && self.panes.all.get(&id).is_some_and(|p| !p.gone && p.ended.is_none() && !p.name.is_empty());
        if !ready {
            return self.failed(lang::t().upload_nowhere.to_owned());
        }
        let batch = Batch { files, pictures };
        match self.panes.all.get_mut(&id).and_then(|p| p.upload.as_mut()) {
            Some(upload) => upload.held.push_back(Held::Files(batch)),
            None => self.start_upload(id, batch, VecDeque::new(), false),
        }
        self.changed();
    }

    /// A picture of the clipboard larger than the `limit` bytes that are read of one was to go to
    /// another machine: said.
    pub fn large_picture(&mut self, limit: usize) {
        if self.machine.is_some() {
            self.paste_to = None;
            self.failed((lang::t().upload_large_picture)(limit as u64 >> 20));
        }
    }

    fn start_upload(&mut self, id: PaneId, batch: Batch, held: VecDeque<Held>, missing: bool) {
        let Some(host) = self.machine.clone() else { return };
        let progress = Arc::new(Progress::default());
        let names: Vec<String> = batch.files.iter().map(Content::name).collect();
        let limit = (self.shared.config.upload_limit as u64) << 20;
        match self.conns.send_files(&host, batch.files, limit, progress.clone(), &mut self.shared.out) {
            Ok(work) => {
                let size = held.iter().map(|h| if let Held::Input(input) = h { input.len() } else { 0 }).sum();
                if let Some(pane) = self.panes.all.get_mut(&id) {
                    pane.upload = Some(Upload { work, progress, names, pictures: batch.pictures, held, size, missing });
                }
            }
            Err(err) => {
                let sent_all = self.send_held(id, held, true);
                self.upload_failed(Trouble::Refused(names.first().cloned().unwrap_or_default(), err.to_string()), sent_all);
            }
        }
    }

    /// The end of `conn` heard: true when it was a copy's.
    pub(super) fn upload_ended(&mut self, conn: ConnId) -> bool {
        let Some(id) = self.panes.all.iter().find(|(_, p)| p.upload.as_ref().is_some_and(|u| u.work.id == conn)).map(|(id, _)| *id) else { return false };
        let Some(upload) = &self.panes.all[&id].upload else { return false };
        let name = || upload.names.get(upload.progress.at()).cloned().unwrap_or_default();
        let came = upload.work.came().unwrap_or_else(|| Err(Trouble::Refused(name(), "the copy ended".into())));
        self.upload_done(id, came);
        true
    }

    /// The copy of the pane `id` given up, and those that wait for it.
    pub(super) fn cancel_upload(&mut self, id: PaneId) {
        self.upload_done(id, Err(Trouble::Cancelled));
    }

    fn upload_done(&mut self, id: PaneId, came: Result<Vec<String>, Trouble>) {
        let Some(mut upload) = self.panes.all.get_mut(&id).and_then(|p| p.upload.take()) else { return };
        let mut held = std::mem::take(&mut upload.held);
        if came == Err(Trouble::Cancelled) {
            held.retain(|h| matches!(h, Held::Input(_)));
        }
        match came {
            Ok(paths) => {
                if id == self.panes.focus {
                    for (width, height, rgba) in std::mem::take(&mut upload.pictures).into_iter().rev() {
                        self.preview_picture(width, height, rgba);
                    }
                }
                let text = paths.iter().map(|p| quoted(&p.chars().filter(|c| !c.is_control()).collect::<String>())).collect::<Vec<_>>().join(" ");
                let place = self.place_of(id);
                if let Some(pane) = self.panes.all.get_mut(&id) {
                    pane.back_to_live(&self.shared, &place);
                    let bytes = if pane.bracketed() { keys::bracketed(&text) } else { text.into_bytes() };
                    pane.send(Request::Input(bytes));
                }
                if !self.send_held(id, held, upload.missing) {
                    self.failed(lang::t().upload_unsent.to_owned());
                }
            }
            Err(trouble) => {
                let sent_all = self.send_held(id, held, true);
                self.upload_failed(trouble, sent_all);
            }
        }
        self.changed();
    }

    /// What waited for a copy typed, up to the next files, which are copied then. With the
    /// files `missing`, no further than an Enter, which would send a message without them:
    /// false when that held something back.
    fn send_held(&mut self, id: PaneId, mut held: VecDeque<Held>, missing: bool) -> bool {
        while let Some(next) = held.pop_front() {
            match next {
                Held::Input(input) if missing && is_enter(&input) => return false,
                Held::Input(input) => {
                    if let Some(pane) = self.panes.all.get_mut(&id) {
                        pane.send(Request::Input(input));
                    }
                }
                Held::Files(batch) => {
                    self.start_upload(id, batch, held, missing);
                    return true;
                }
            }
        }
        true
    }

    fn upload_failed(&mut self, trouble: Trouble, sent_all: bool) {
        let t = lang::t();
        let cancelled = trouble == Trouble::Cancelled;
        let mut words = match trouble {
            Trouble::Folder(name) => (t.upload_folder)(&name),
            Trouble::NoFile(name) => (t.upload_no_file)(&name),
            Trouble::Large(name) => (t.upload_large)(&name, self.shared.config.upload_limit as u64),
            Trouble::Unread(name, why) | Trouble::Refused(name, why) => (t.upload_failed)(&name, &why),
            Trouble::Cancelled => t.upload_cancelled.to_owned(),
        };
        if !sent_all {
            words = format!("{words} · {}", t.upload_unsent);
        }
        if cancelled {
            self.tell(words, Tone::Look, TOLD_FOR);
        } else {
            eprintln!("subline-terminal: {words}");
            self.tell(words, Tone::Alarm, TOLD_FOR * 2);
        }
    }

    /// Every TICK: how far the copies are is drawn again.
    pub(super) fn tick_uploads(&mut self) {
        if self.panes.all.values().any(|p| p.upload.is_some()) {
            self.changed();
        }
    }
}
