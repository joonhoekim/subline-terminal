//! A pane: a session shown in the window, with what the window keeps of it. What is done to the
//! session attached (its notices, input, scrolling, finding, selecting) is the pane's; the window
//! hands each method what all its panes share, and where the pane is.

use std::{collections::VecDeque, time::Instant};

use subline_terminal_proto::{self as proto, Exit, Notice, Request, Screen, Size};

use super::{Shared, TOLD_FOR, Tone, conn::Conn, roles::Part, select, split::Placement};
use crate::{find, lang, links, picture, rect::Rect, scroll, selection};

/// A pane's number in its window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PaneId(pub(super) u32);

/// Where a pane is in the window and what lies over it, as the window tells it; buffer pixels.
#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    /// Below the pane's header: what its screen, bars and lines lie in, and the magnified page is
    /// kept over.
    pub(super) body: Rect,
    /// Inside the margin: where its cells go, and the width its lines are shown in.
    pub(super) text: Rect,
    /// Rows at the pane's bottom a context line lies over.
    pub(super) covered: usize,
    /// The settings lie over the window: the pane shows no bars and is not moved along.
    pub(super) overlaid: bool,
    /// The pane's scrollbar's thumb is held, or the bar's along its bottom.
    pub(super) bar_held: bool,
    pub(super) along_held: bool,
}

/// What is done with a command's output once the daemon sends it.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) enum OutputTo {
    #[default]
    Clipboard,
    /// The clipboard, under the command it is of.
    ClipboardUnder(String),
    /// A file, opened in `open.file`'s program.
    File,
}

/// What the rows asked of the history are for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum TextFor {
    Clipboard,
    /// A file, opened in `open.file`'s program.
    File,
}

/// What a folder the daemon tells (`Cwd`) is for: a new window there, or a new pane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CwdFor {
    NewWindow,
    Split(Placement),
}

/// The commands typed in the session as shown over its right side: the newest first, as the
/// daemon tells them; which is chosen.
#[derive(Debug, Default)]
pub(super) struct CommandHistory {
    pub(super) commands: Vec<proto::Command>,
    pub(super) selected: usize,
    /// The daemon has answered: until then no commands is not yet none.
    pub(super) heard: bool,
}

/// Whether the view goes along a long line shown whole with the cursor. What is typed comes back
/// in any number of screens, so it goes on until something ends it: the view moved along by hand,
/// or a match gone to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Follow {
    No,
    /// A line is typed.
    Line,
    /// The line was entered: as far as the line under it, and not with the output after.
    ToNextLine,
}

pub(super) struct Pane {
    pub(super) conn: Conn,
    pub(super) name: String,
    /// The parent its session takes once the daemon has made it and told its name: the group
    /// of the pane it was split from.
    pub(super) parent_to: Option<proto::SessionId>,
    /// What its session is to the panes' arrangement.
    pub(super) part: Part,
    /// The sessions asked for (`New`, `Attach`) that the daemon has yet to show or refuse.
    pub(super) awaited: usize,
    pub(super) title: String,
    pub(super) screen: Option<Screen>,
    /// The pictures of the session shown that its screens named.
    pub(super) pictures: picture::Pictures,
    pub(super) sent: Option<Size>,
    pub(super) history: scroll::History,
    /// Whether the daemon was asked for the line above the view too.
    pub(super) asked_above: bool,
    /// Output came while looking back, and has not been seen.
    pub(super) unseen: bool,
    /// The prompts' lines up from the bottom, for the scrollbar's ticks.
    pub(super) prompt_lines: Vec<usize>,
    /// The jumps to a prompt waiting for the daemon's prompts: how many prompts up (below 0)
    /// or down, each press one more.
    pub(super) pending_jump: isize,
    /// Long lines shown whole (the daemon joins what it wrapped), and how far along the view is,
    /// buffer pixels; whether the cursor is followed along.
    pub(super) unwrap: bool,
    pub(super) hscroll: scroll::Scroller,
    pub(super) follow_cursor: Follow,
    /// When the bar along the bottom goes away, and where the view was along when last drawn.
    pub(super) along_until: Option<Instant>,
    pub(super) along_seen: f64,
    /// How far the view is magnified (1 is not at all) and where the magnified page sits, in buffer pixels; the PTY's
    /// size stays as it is.
    pub(super) magnified: f32,
    pub(super) pan: (f32, f32),
    /// Glyphs are drawn at the magnified size once a pinch has settled, sharp.
    pub(super) sharp: bool,
    /// The magnified page moved about by a finger, across and down, as paper: `px` is minus the pan.
    pub(super) panner: [scroll::Scroller; 2],
    /// The wheel's leftover on a full-screen program.
    pub(super) wheel: f64,
    /// Partial steps along the workbench's horizontal axis.
    pub(super) horizontal_wheel: f64,
    pub(super) selection: Option<selection::Selection>,
    /// Selecting with the keys: its cursor and where selecting began.
    pub(super) select: Option<select::Select>,
    /// A selection was copied and its rows are on their way.
    pub(super) select_cut: Option<select::Cut>,
    /// The text selected with the keys to be sent to a session, for the view to take.
    pub(super) to_send: Option<String>,
    /// The screen's links, paths and hashes labelled, waiting for a label to be typed.
    pub(super) hints: Option<crate::hints::Hints>,
    /// The find bar, while it is up.
    pub(super) find: Option<find::Find>,
    /// The commands typed in the session, over its right side, while they are shown.
    pub(super) command_history: Option<CommandHistory>,
    /// The exit notice while the pane waits for the session list or its next attachment.
    pub(super) ended: Option<Exit>,
    /// The session went from the list before it told the pane it ended:
    /// once it does, the pane goes on as when it is cleared away.
    pub(super) gone: bool,
    /// Where the command output asked for goes when it comes.
    pub(super) output_to: OutputTo,
    /// What the folders asked for are for, in the order asked.
    pub(super) cwd_for: VecDeque<CwdFor>,
    /// The rows of the history were asked for, and where they go.
    pub(super) text_for: Option<TextFor>,
    /// Lines up from the bottom, where what came while the user was away begins.
    pub(super) fresh: Option<usize>,
    /// Files on their way to the machine the session is on, their paths typed once there.
    pub(super) upload: Option<super::uploads::Upload>,
    /// Something was typed and nothing of the session heard since.
    pub(super) unheard: bool,
    /// Text of many lines waiting to be pasted, asked about along the bottom, and how many
    /// characters that show nothing were taken out of it.
    pub(super) pending_paste: Option<(String, usize)>,
    /// The link the pointer is over, underlined, and the cell it was looked for at.
    pub(super) link_under: Option<links::Link>,
    pub(super) link_cell: Option<(usize, usize)>,
    /// The cell the program last heard of the mouse at.
    pub(super) mouse_cell: Option<(usize, usize)>,
    /// A notice or the bell came while another pane had the keys: a badge on the header until
    /// this one has them.
    pub(super) alerted: bool,
    /// What its daemon has of whether it can be seen.
    pub(super) told_visible: bool,
}

impl Pane {
    pub(super) fn new(conn: Conn, unwrap: bool) -> Self {
        Self {
            conn,
            name: String::new(),
            parent_to: None,
            part: Part::default(),
            awaited: 0,
            title: String::new(),
            screen: None,
            pictures: picture::Pictures::default(),
            sent: None,
            history: scroll::History::default(),
            asked_above: false,
            unseen: false,
            prompt_lines: Vec::new(),
            pending_jump: 0,
            unwrap,
            hscroll: scroll::Scroller::default(),
            follow_cursor: Follow::No,
            along_until: None,
            along_seen: 0.0,
            magnified: 1.0,
            pan: (0.0, 0.0),
            sharp: false,
            panner: Default::default(),
            wheel: 0.0,
            horizontal_wheel: 0.0,
            selection: None,
            select: None,
            select_cut: None,
            to_send: None,
            hints: None,
            find: None,
            command_history: None,
            ended: None,
            gone: false,
            output_to: OutputTo::Clipboard,
            cwd_for: VecDeque::new(),
            text_for: None,
            fresh: None,
            upload: None,
            unheard: false,
            pending_paste: None,
            link_under: None,
            link_cell: None,
            mouse_cell: None,
            alerted: false,
            told_visible: true,
        }
    }

    pub(super) fn send(&mut self, request: Request) {
        if matches!(request, Request::New { .. } | Request::Attach { .. }) {
            self.awaited += 1;
        }
        match (&mut self.upload, request) {
            (Some(upload), Request::Input(input)) => upload.hold(input),
            (_, request) => self.conn.send(&request),
        }
    }

    /// The session's folder asked for, for `what`.
    pub(super) fn ask_cwd(&mut self, what: CwdFor) {
        self.cwd_for.push_back(what);
        self.send(Request::Cwd);
    }

    /// Whether the pane has the keys, told to the daemon once a session was asked for: it tells
    /// the program (mode 1004), and the pane with them sets the session's size.
    pub(super) fn tell_focus(&mut self, on: bool) {
        if !self.name.is_empty() || self.sent.is_some() {
            self.send(Request::Focus(on));
        }
    }

    /// What is told once a session was asked for: that the pane puts notifications up, the window's colours, and how it
    /// shows long lines; neither while the settings lie over the window.
    pub(super) fn attached_prefs(&mut self, shared: &Shared, overlaid: bool) {
        if shared.notifies {
            self.send(Request::Notifies);
            self.send(Request::Window(shared.window));
        }
        self.send_colors(shared, overlaid);
        if self.unwrap && !overlaid {
            self.send(Request::Unwrap(true));
        }
    }

    /// The window's colours to the session, which answers programs that ask with them.
    pub(super) fn send_colors(&mut self, shared: &Shared, overlaid: bool) {
        if !overlaid {
            self.send(Request::Colors(shared.palette.colors()));
        }
    }

    /// Another session is coming to this pane: what it kept of the one before goes.
    pub(super) fn switched(&mut self) {
        self.history = scroll::History::default();
        self.asked_above = false;
        self.hscroll.reset();
        self.follow_cursor = Follow::No;
        self.selection = None;
        self.find = None;
        self.unseen = false;
        self.fresh = None;
        self.text_for = None;
        self.prompt_lines.clear();
        self.pictures.clear();
    }

    /// On a new connection (to the new daemon), the session shown attached again at `size`.
    pub(super) fn connected(&mut self, conn: Conn, size: Size, shared: &Shared, overlaid: bool) {
        (self.conn, self.told_visible) = (conn, true);
        self.unheard = false;
        // What was asked of the daemon gone is not answered.
        self.cwd_for.clear();
        self.awaited = 0;
        self.pictures = picture::Pictures::default();
        self.sent = Some(size);
        self.fresh = None;
        self.text_for = None;
        self.history = scroll::History::default();
        self.asked_above = false;
        if !self.name.is_empty() {
            let name = self.name.clone();
            self.send(Request::Attach { name, size });
            self.attached_prefs(shared, overlaid);
        }
    }

    /// The notices of the session that are the pane's alone.
    pub(super) fn notice(&mut self, shared: &mut Shared, place: &Place, notice: Notice) {
        match notice {
            // Rows of the screen shown, on it.
            Notice::Rows(rows) => {
                let Some(mut screen) = self.screen.take() else { return };
                if screen.apply(rows) {
                    self.screen_came(shared, place, screen);
                }
            }
            Notice::Screen(screen) => self.screen_came(shared, place, screen),
            Notice::Clipboard(text) => shared.set_clipboard(text),
            Notice::Found(found) => {
                if let Some(find) = &mut self.find {
                    find.came(found);
                    self.show_found(shared, place);
                    shared.changed();
                }
            }
            Notice::History(commands) => {
                if let Some(h) = &mut self.command_history {
                    h.selected = h.selected.min(commands.len().saturating_sub(1));
                    h.commands = commands;
                    h.heard = true;
                    shared.changed();
                }
            }
            Notice::Prompts(prompts) => {
                self.prompt_lines.clone_from(&prompts);
                self.jump_to_prompt(shared, place, prompts);
                shared.changed();
            }
            Notice::CommandOutput(text) => self.output_came(shared, text),
            Notice::TextRows(rows) => self.select_rows_came(shared, rows),
            Notice::Peek { name, screen } if name == self.name && self.text_for.is_some() => {
                let (to, Some(screen)) = (self.text_for.take(), screen) else { return };
                let file = to == Some(TextFor::File);
                let mut lines = if file { screen.text() } else { screen.lines() };
                while lines.last().is_some_and(String::is_empty) {
                    lines.pop();
                }
                if file {
                    return shared.open_text(&self.name, &(lines.join("\n") + "\n"));
                }
                let first = lines.iter().position(|line| !line.is_empty()).unwrap_or(lines.len());
                let lines = &lines[first..];
                shared.set_clipboard(lines.join("\n"));
                shared.tell((lang::t().context_copied)(lines.len()), Tone::Look, TOLD_FOR);
            }
            Notice::New { up } => {
                self.fresh = up;
                shared.changed();
            }
            Notice::Image { id, version, width, height, rgba } => {
                if self.pictures.arrived(id, picture::Picture { version, width, height, rgba: rgba.into() }) {
                    shared.changed();
                }
            }
            _ => {}
        }
    }

    fn screen_came(&mut self, shared: &mut Shared, place: &Place, screen: Screen) {
        (self.link_under, self.link_cell, self.hints) = (None, None, None);
        // New output moved what is selected up with the rows.
        if let Some(select) = self.select.as_mut().filter(|_| screen.scrolled > 0) {
            select.cursor.0 += screen.scrolled;
            if let Some((anchor, _)) = &mut select.anchor {
                anchor.0 += screen.scrolled;
            }
        }
        if self.history.output(screen.scrolled, shared.fonts.cell_height as f64) {
            self.unseen = true;
        }
        for id in self.pictures.screen(&screen) {
            self.send(Request::Image { id });
        }
        let cursor = (screen.cursor.visible && screen.offset == 0).then_some(screen.cursor.col as usize);
        let other_line = screen.scrolled > 0 || self.screen.as_ref().is_some_and(|s| s.cursor.row != screen.cursor.row);
        self.screen = Some(screen);
        if let Some(col) = cursor.filter(|_| self.follow_cursor != Follow::No) {
            self.show_col(shared, place, col);
            if self.follow_cursor == Follow::ToNextLine && other_line {
                self.follow_cursor = Follow::No;
            }
        }
        shared.changed();
    }

    /// A command's output, come from the daemon, goes where it was asked for.
    fn output_came(&mut self, shared: &mut Shared, text: String) {
        match std::mem::take(&mut self.output_to) {
            OutputTo::Clipboard => shared.set_clipboard(text),
            OutputTo::ClipboardUnder(command) => shared.set_clipboard(format!("$ {command}\n{text}")),
            OutputTo::File => shared.open_text(&self.name, &text),
        }
    }

    /// Every TICK: the scrollbar's prompts kept up while it shows, the history while it is shown,
    /// and the bars let go after they lingered.
    pub(super) fn tick(&mut self, shared: &mut Shared, place: &Place) {
        if self.scrollbar(shared, place).is_some() {
            self.send(Request::Prompts);
        }
        if self.command_history.is_some() {
            self.send(Request::History);
        }
        if self.along_until.is_some_and(|t| t <= Instant::now()) {
            self.along_until = None;
            shared.changed();
        }
        if self.history.expire(Instant::now()) {
            shared.changed();
        }
    }

    /// Moves what moves by itself (the scrollers sliding on, the page settling) on to `now`.
    pub(super) fn animate(&mut self, shared: &mut Shared, place: &Place, now: Instant) {
        if self.history.motion.is_moving() {
            self.history.motion.step(self.max_scroll(shared), now);
            self.follow_scroll(shared, place);
            shared.dirty = true;
        }
        if self.hscroll.is_moving() {
            self.hscroll.step(self.max_hscroll(shared, place), now);
            shared.dirty = true;
        }
        if self.panner.iter().any(scroll::Scroller::is_moving) {
            let range = self.pan_range(place);
            for (p, max) in self.panner.iter_mut().zip(range) {
                p.step(max, now);
            }
            self.pan = (-self.panner[0].px as f32, -self.panner[1].px as f32);
            shared.dirty = true;
        }
    }

    /// Whether something moves by itself, wanting frames until it stops.
    pub(super) fn moving(&self) -> bool {
        self.history.motion.is_moving() || self.hscroll.is_moving() || self.panner.iter().any(scroll::Scroller::is_moving)
    }

    pub(super) fn max_scroll(&self, shared: &Shared) -> f64 {
        self.screen.as_ref().map_or(0.0, |s| s.history as f64 * shared.fonts.cell_height as f64)
    }

    /// How far the view can be moved along: long lines are shown whole and are wider than it.
    pub(super) fn max_hscroll(&self, shared: &Shared, place: &Place) -> f64 {
        let Some(screen) = self.screen.as_ref().filter(|s| self.unwrap && !s.modes.alt_screen && !place.overlaid) else { return 0.0 };
        (screen.cols as f64 * shared.fonts.cell_width as f64 - place.text.w as f64).max(0.0)
    }

    /// Keeps the magnified page over the whole pane.
    pub(super) fn clamp_pan(&mut self, place: &Place) {
        let (w, h, z) = (place.body.w, place.body.h, self.magnified);
        self.pan = ((self.pan.0).clamp(w * (1.0 - z), 0.0), (self.pan.1).clamp(h * (1.0 - z), 0.0));
    }

    /// How far the magnified page can move, across and down, buffer pixels.
    pub(super) fn pan_range(&self, place: &Place) -> [f64; 2] {
        let z = self.magnified as f64 - 1.0;
        [place.body.w as f64 * z, place.body.h as f64 * z]
    }

    /// After a pinch: back to not magnified when nearly so, else the font at the magnified size for sharp glyphs.
    pub(super) fn magnify_settled(&mut self, shared: &mut Shared) {
        if self.magnified < 1.05 {
            self.magnified = 1.0;
            self.pan = (0.0, 0.0);
        }
        self.panner.iter_mut().for_each(scroll::Scroller::reset);
        self.sharp = self.magnified != 1.0;
        shared.changed();
    }

    /// Whether the program takes pasted text in brackets.
    pub(super) fn bracketed(&self) -> bool {
        self.screen.as_ref().is_some_and(|s| s.modes.bracketed_paste)
    }

    /// The selection's text onto the clipboard.
    pub(super) fn copy_selection(&self, shared: &mut Shared) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        shared.set_clipboard(sel.text(screen));
    }

    /// The selection just made onto the clipboard (`selection.copy`), unless it is of blank
    /// cells alone: what the clipboard has is worth more.
    pub(super) fn copy_selected(&self, shared: &mut Shared) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        let text = sel.text(screen);
        if !text.trim().is_empty() {
            shared.set_clipboard(text);
        }
    }

    /// As `copy_selection`, without the indentation the lines share.
    pub(super) fn copy_without_indent(&self, shared: &mut Shared) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        shared.set_clipboard(sel.text_without_indent(screen));
    }

    /// A selection made: it is the primary selection, for a middle click to paste.
    pub(super) fn selected(&self, shared: &mut Shared) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        shared.set_primary(sel.text(screen));
    }
}
