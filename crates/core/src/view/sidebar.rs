//! The sessions beside the terminal, and the edge that resizes them.

use super::*;

/// Logical pixels the pointer moves a session pressed in the sidebar before it drags it.
const REORDER_AFTER: f64 = 4.0;

/// The sessions at the window's left, and whether they show and have the keys.
pub(super) struct Sidebar {
    pub(super) list: picker::Picker,
    /// The list beside the session; false, the session maximized. Each window's own.
    pub(super) expanded: bool,
    /// The list over the session for now (collapsed or narrow), until the keys go back.
    pub(super) drawer: bool,
    /// The keys go to the list.
    pub(super) focused: bool,
    /// The session the list's chosen one is looked at in for now, and its screen once peeked.
    pub(super) browse: Option<(String, Option<Screen>)>,
}

impl View {
    /// The running session at a surface point of the sidebar.
    pub(super) fn side_running_at(&self, at: (f64, f64)) -> Option<String> {
        let (row, col) = self.side_cell(at)?;
        let (cols, rows) = (self.side_shown() as u16, self.full_grid().rows);
        self.sidebar.list.side_session_at(row, col, cols, rows).filter(|s| s.ended.is_none()).map(|s| s.name.clone())
    }

    /// The session held in the sidebar follows the point: once it has moved far enough it is
    /// dragged, shown at the place it would take, and a menu over it goes.
    pub(super) fn reorder_drag_to(&mut self, at: (f64, f64)) {
        if let Some(Grab::Session { name, from, by }) = &self.pointer.grab {
            let after = by.of(REORDER_AFTER, TAP_SLOP);
            if (at.0 - from.0).hypot(at.1 - from.1) < after {
                return;
            }
            self.pointer.grab = self.sidebar.list.move_start(name).then_some(Grab::Reorder);
            if self.pointer.grab.is_some() {
                self.pointer.menu = None;
            }
        }
        if self.pointer.grab != Some(Grab::Reorder) {
            return;
        }
        let row = (at.1 * self.shared.scale - self.side_origin().1 as f64) / self.window_cell_grid().cell.1 as f64;
        self.sidebar.list.move_over(row.floor() as isize);
        self.changed();
    }

    /// The session dragged let go: the daemon is asked to keep it there.
    pub(super) fn reorder_done(&mut self) {
        self.pointer.grab = None;
        if let Some((id, before)) = self.sidebar.list.move_done() {
            self.conns.window.send(&Request::numbered(id, Act::Move { before }));
        }
        self.changed();
    }

    /// The session dragged put back where it was.
    pub(super) fn reorder_cancel(&mut self) {
        self.pointer.grab = None;
        self.sidebar.list.move_cancel();
        // The finger that dragged it does not press what it is over when it goes.
        if let Some(f) = &mut self.touch.finger {
            f.moved = true;
        }
        self.changed();
    }

    /// The session chosen while the list has the keys, else the focused pane's, moved `by`
    /// places down the running ones (less than 0: up).
    pub(super) fn move_session(&mut self, by: isize) {
        let name = self.sidebar.list.chosen_name().filter(|_| self.sidebar.focused).unwrap_or_else(|| self.pane().name.clone());
        if let Some((id, before)) = self.sidebar.list.move_by(&name, by) {
            self.conns.window.send(&Request::numbered(id, Act::Move { before }));
            self.sidebar.list.side_follow();
            self.changed();
        }
    }

    /// Whether the point is on the list's right edge, or `slop` columns from it.
    pub(super) fn edge_at(&self, (x, y): (f64, f64), slop: usize) -> bool {
        let cols = self.side_cols();
        let row = (y * self.shared.scale - self.side_origin().1 as f64) / self.shared.fonts.cell_height as f64;
        let col = self.side_col(x);
        cols > 0 && row >= 0.0 && col >= 0.0 && (col as usize).abs_diff(cols - 1) <= slop
    }

    /// A press on the list's right edge, or `slop` columns from it, takes it to drag.
    pub(super) fn edge_press(&mut self, at: (f64, f64), slop: usize) -> bool {
        let on = self.edge_at(at, slop);
        if on {
            self.pointer.grab = Some(Grab::Edge);
        } else if self.pointer.grab == Some(Grab::Edge) {
            self.pointer.grab = None;
        }
        on
    }

    /// The edge dragged across: the list follows, the session keeps its size until let go.
    pub(super) fn edge_drag_to(&mut self, (x, _): (f64, f64)) {
        let most = 60.0_f64.min(self.side_room() as f64).max(16.0);
        self.shared.config.sidebar_width = (self.side_col(x) + 0.5).round().clamp(16.0, most) as f32;
        self.changed();
    }

    /// The edge let go: the session takes the rest, and the width is written down.
    pub(super) fn edge_done(&mut self) {
        self.pointer.grab = None;
        self.fit();
        let width = self.shared.config.sidebar_width as i64;
        self.shared.write_setting("sessions.sidebar_width", width);
        self.changed();
    }

    /// A press on the sidebar's cell: the keys come to it, and a session pressed is shown here.
    pub(super) fn side_tap(&mut self, row: usize, col: usize) {
        let (cols, rows, how) = (self.side_shown() as u16, self.full_grid().rows, self.side_press());
        self.keys_away();
        self.sidebar.focused = true;
        if let Some(choice) = self.sidebar.list.side_tap(row, col, cols, rows, how) {
            self.side_choose(choice);
        }
        self.follow_browse();
        self.changed();
    }

    /// How a press on a session counts with the modifiers held: one more is marked with Ctrl,
    /// on macOS with Cmd (Ctrl and a press is the right button's there).
    pub(super) fn side_press(&self) -> picker::Press {
        let m = self.modifiers;
        match (m.shift, if cfg!(target_os = "macos") { m.logo } else { m.ctrl }) {
            (true, _) => picker::Press::Range,
            (false, true) => picker::Press::Toggle,
            (false, false) => picker::Press::Plain,
        }
    }

    /// The sidebar collapsed, the session alone, or brought back beside it.
    pub(super) fn toggle_expanded(&mut self) {
        self.end_layout_grab();
        self.sidebar.expanded = !self.sidebar.expanded;
        self.side_unfocus();
        self.fit();
        self.changed();
    }

    /// The keys to the list, to search it and choose; over the session when it is collapsed.
    pub(super) fn side_focus(&mut self) {
        self.keys_away();
        self.sidebar.drawer = self.side_cols() == 0;
        self.sidebar.focused = true;
        self.sidebar.list.side_follow();
        // What the daemon does not tell as it changes (the times seen and used) is asked for.
        self.conns.window.send(&Request::List);
        self.changed();
    }

    /// The keys back to the session; the list marks the session shown, and what was looked
    /// at goes.
    pub(super) fn side_unfocus(&mut self) {
        (self.sidebar.focused, self.sidebar.drawer, self.sidebar.browse) = (false, false, None);
        self.sidebar.list.choose_current();
        self.changed();
    }

    /// What was chosen on the list: as on the list over the window, but the list stays.
    pub(super) fn side_choose(&mut self, choice: picker::Choice) {
        use picker::Choice;
        match choice {
            Choice::Close => self.side_unfocus(),
            Choice::Attach(name) if name == self.pane().name => self.side_unfocus(),
            c @ (Choice::Attach(_) | Choice::New(_) | Choice::Open(_) | Choice::Beside(_)) => {
                self.side_unfocus();
                self.choose(c);
            }
            Choice::Settings => self.open_settings(),
            Choice::Help => self.open_help(),
            c => self.choose(c),
        }
        self.follow_browse();
    }

    /// While the list has the keys, the session chosen on it is looked at, not attached, until
    /// it is taken up or the keys go back; one a pane shows is not (its pane is marked instead).
    pub(super) fn follow_browse(&mut self) {
        let chosen = self.sidebar.list.chosen_name().filter(|n| self.sidebar.focused && self.pane_showing(n).is_none());
        if chosen.as_ref() == self.sidebar.browse.as_ref().map(|(n, _)| n) {
            return;
        }
        self.sidebar.browse = chosen.map(|n| (n, None));
        self.ask_browse();
        self.changed();
    }

    /// The session looked at, asked for again.
    pub(super) fn ask_browse(&mut self) {
        if let Some((name, _)) = &self.sidebar.browse {
            let (name, rows) = (name.clone(), self.grid_of(self.panes.focus).rows);
            self.conns.window.send(&Request::named(name, Act::Peek { offset: 0, rows }));
        }
    }

    /// A key while the list has them: the terminal's keys that make sense there, the list's own
    /// otherwise.
    pub(super) fn side_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        let m = self.modifiers;
        match action {
            Some(Action::Sidebar) => self.toggle_expanded(),
            Some(Action::Sessions | Action::FocusLeft) => {}
            // Up and down the sessions, as the arrows alone go.
            Some(way @ (Action::FocusUp | Action::FocusDown)) => {
                let keysym = if way == Action::FocusUp { Keysym::Up } else { Keysym::Down };
                self.sidebar.list.side_follow();
                self.sidebar.list.key(&Key { keysym, utf8: None }, &Modifiers::default());
                self.follow_browse();
            }
            // The sidebar is no pane: right of it are the panes, the one that had the keys last.
            Some(Action::FocusRight) => self.side_unfocus(),
            Some(Action::EndSession) => {
                self.sidebar.list.side_follow();
                match self.sidebar.list.end() {
                    // The session shown ended: the keys go back to it, for what it says.
                    Some(picker::Choice::Kill(name)) if name == self.pane().name => {
                        self.side_unfocus();
                        self.choose(picker::Choice::Kill(name));
                    }
                    Some(choice) => self.side_choose(choice),
                    None => {}
                }
            }
            Some(
                action @ (Action::OpenConfig
                | Action::Help
                | Action::NewWindow
                | Action::CloseWindow
                | Action::ClosePane
                | Action::Paste
                | Action::FontBigger
                | Action::FontSmaller
                | Action::FontReset
                | Action::NewSession
                | Action::NextSession
                | Action::NextWaiting
                | Action::LastSession
                | Action::PreviousSession
                | Action::MoveSessionUp
                | Action::MoveSessionDown
                | Action::GoTo(_)),
            ) => {
                self.perform(action);
            }
            _ => {
                self.sidebar.list.side_follow();
                if let Some(choice) = self.sidebar.list.key(event, &m) {
                    self.side_choose(choice);
                }
                self.follow_browse();
            }
        }
        self.changed();
    }

    /// The settings' page left for the sessions' (its tab, ^Tab): the list beside the session
    /// has the keys.
    pub(super) fn page_left(&mut self) {
        if self.page.as_ref().is_some_and(|p| p.tab == picker::Tab::Sessions) {
            self.page = None;
            self.set_title();
            self.side_focus();
        }
    }

    /// The settings over the window.
    pub(super) fn open_settings(&mut self) {
        self.open_page(picker::Tab::Settings);
    }

    /// What the terminal is and its keys, over the window.
    pub(super) fn open_help(&mut self) {
        self.open_page(picker::Tab::Help);
    }

    fn open_page(&mut self, tab: picker::Tab) {
        self.end_layout_grab();
        self.keys_away();
        self.side_unfocus();
        let mut page = picker::Picker::over(&self.pane().name);
        page.set_keymap(&self.shared.config.keys);
        page.show(tab);
        self.page = Some(page);
        self.set_title();
        self.changed();
    }

    /// The session to start on: the one used last that no window shows, else a new one. When
    /// `gone` is cleared away, the one to go to is the nearest to it on the list that no
    /// window shows, the next before the one above; when another took it off the list, the
    /// nearest to where it was.
    pub(super) fn go_recent(&mut self, gone: Option<&str>) {
        let sessions = &self.sidebar.list.sessions;
        let free = |s: &&proto::SessionInfo| s.ended.is_none() && s.attached == 0 && !self.shows(&s.name) && Some(s.name.as_str()) != gone;
        let was = |name: &str| self.went.iter().find(|(n, _)| n == name).map(|(_, at)| *at);
        let near = gone.and_then(|name| sessions.iter().position(|s| s.name == name).or_else(|| was(name))).and_then(|at| {
            let (before, after) = sessions.split_at(at.min(sessions.len()));
            after.iter().find(free).or_else(|| before.iter().rev().find(free))
        });
        let recent = near.or_else(|| sessions.iter().filter(free).max_by_key(|s| s.used_ms)).map(|s| s.name.clone());
        self.choose(match recent {
            Some(name) => picker::Choice::Attach(name),
            None => picker::Choice::New(None),
        });
    }

    /// The focused pane's session, ended, cleared away: the pane closes, or alone shows another.
    pub(super) fn dismiss(&mut self) {
        self.dismiss_pane(self.panes.focus);
    }

    /// Pane `id`'s ended session cleared away.
    pub(super) fn dismiss_pane(&mut self, id: PaneId) {
        let Some(name) = self.panes.all.get(&id).map(|p| p.name.clone()) else { return };
        self.kill(name);
        self.cleared(id);
    }

    /// The sessions running that no other pane shows, in the list's order: another by `by` from
    /// the one shown.
    pub(super) fn step_session(&mut self, by: isize) {
        let running: Vec<String> = self.sidebar.list.running().into_iter().filter(|n| !self.shown_beside(n)).collect();
        if running.is_empty() {
            return;
        }
        let at = running.iter().position(|n| *n == self.pane().name).map_or(0, |i| i as isize);
        let to = (at + by).rem_euclid(running.len() as isize) as usize;
        self.choose(picker::Choice::Attach(running[to].clone()));
    }
}
