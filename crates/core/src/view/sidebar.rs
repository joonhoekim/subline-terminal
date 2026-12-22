//! The sessions beside the terminal, and the edge that resizes them.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum SidePoint {
    Cell(usize, usize),
    Pixel(f32, f32),
}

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
    /// Trackpad and touch distances are logical pixels. A notch moves one styled entry.
    pub(super) fn scroll_sidebar(&mut self, pixels: f64, notches: i32) {
        if let Some(panel) = self.panel() {
            let items = if notches != 0 { notches as f64 } else { pixels * self.shared.scale / panel.step as f64 };
            self.sidebar.list.scroll_items(items);
        } else {
            let lines = self.wheel_lines(pixels, notches);
            self.sidebar.list.scroll_side(lines);
        }
    }

    pub(super) fn side_hit(&self, point: SidePoint) -> Option<picker::Hit> {
        match point {
            SidePoint::Cell(row, col) => self.sidebar.list.side_hit_at(row, col, self.side_shown() as u16, self.full_grid().rows),
            SidePoint::Pixel(x, y) => self.panel()?.hit(x, y),
        }
    }

    pub(super) fn session_at_side(&self, at: (f64, f64)) -> Option<&proto::SessionInfo> {
        let point = self.side_point(at)?;
        self.sidebar.list.session_hit(self.side_hit(point))
    }

    /// The running session at a surface point of the sidebar.
    pub(super) fn side_running_at(&self, at: (f64, f64)) -> Option<String> {
        self.session_at_side(at).filter(|s| s.ended.is_none()).map(|s| s.name.clone())
    }

    /// The session held in the sidebar follows the point: once it has moved far enough it is
    /// dragged, shown at the place it would take among the others or on the panes, and a menu
    /// over it goes.
    pub(super) fn reorder_drag_to(&mut self, at: (f64, f64)) {
        if let Some(Grab::Session { name, from, by }) = &self.pointer.grab {
            let after = by.of(REORDER_AFTER, TAP_SLOP);
            if (at.0 - from.0).hypot(at.1 - from.1) < after {
                return;
            }
            let (name, by) = (name.clone(), *by);
            self.pointer.grab = self.sidebar.list.move_start(&name).then_some(Grab::Reorder { name, at, by });
            if self.pointer.grab.is_some() {
                self.pointer.menu = None;
            }
        }
        let Some(Grab::Reorder { at: over, .. }) = &mut self.pointer.grab else { return };
        *over = at;
        if self.side_point(at).is_some() {
            let row = match self.panel() {
                Some(panel) => panel.drag_row((at.1 * self.shared.scale) as f32, self.sidebar.list.item_rows()),
                None => (at.1 * self.shared.scale - self.side_origin().1 as f64) / self.window_cell_grid().cell.1 as f64,
            };
            self.sidebar.list.move_over(row);
        } else {
            self.sidebar.list.move_away();
        }
        self.changed();
    }

    /// The session dragged let go: on the panes, dropped there; in the sidebar, the daemon is
    /// asked to keep it at its place, and this window's panes follow its group.
    pub(super) fn reorder_done(&mut self) {
        if let Some(Grab::Reorder { name, at, by }) = self.pointer.grab.take()
            && self.side_point(at).is_none()
            && self.pane_at(at).is_some()
        {
            self.sidebar.list.move_cancel();
            self.drop_in(name, at, by);
            return self.changed();
        }
        if let Some(moved) = self.sidebar.list.move_done() {
            self.ask_moved(&moved);
            if let Some((was, now)) = moved.parent {
                self.follow_group(moved.id, was, now);
            }
        }
        self.changed();
    }

    /// What a session moved in the list asks of the daemon: its parent, then its place.
    fn ask_moved(&mut self, moved: &picker::Moved) {
        if let Some((_, parent)) = moved.parent {
            self.conns.window.send(&Request::numbered(moved.id, Act::SetParent(parent)));
        }
        if let Some(before) = moved.before {
            self.conns.window.send(&Request::numbered(moved.id, Act::Move { before }));
        }
    }

    /// The pane of the session numbered `id` in this window.
    fn pane_of_session(&self, id: SessionId) -> Option<PaneId> {
        let s = self.sidebar.list.sessions.iter().find(|s| s.id == id)?;
        self.pane_showing(&s.name)
    }

    /// Session `id` moved from under `was` to under `now` in the list: this window's panes
    /// follow. With no pane of its own here, it opens beside its new parent's pane; with one,
    /// it closes when its old parent is shown here and its new one is not.
    fn follow_group(&mut self, id: SessionId, was: Option<SessionId>, now: Option<SessionId>) {
        let Some(name) = self.sidebar.list.sessions.iter().find(|s| s.id == id).map(|s| s.name.clone()) else { return };
        let (own, new, old) = (self.pane_showing(&name), now.and_then(|p| self.pane_of_session(p)), was.and_then(|p| self.pane_of_session(p)));
        match (own, new, old) {
            (None, Some(from), _) if !self.refused_narrow() => drop(self.open_pane(from, Placement::Mode, split::Shows::Attach(name), false)),
            (Some(pane), None, Some(_)) => self.close_pane(pane, None),
            _ => {}
        }
    }

    /// Pane `id` closed by the user's doing: its session leaves its parent's group when this
    /// window shows the parent, as the pane was the group's place here.
    pub(super) fn leave_group(&mut self, id: PaneId) {
        let Some(name) = self.panes.all.get(&id).map(|p| p.name.clone()) else { return };
        let parent = self.sidebar.list.parent_name(&name).filter(|p| self.pane_showing(p).is_some_and(|other| other != id));
        if parent.is_some()
            && let Some((session, _)) = self.sidebar.list.reparent(&name, None)
        {
            self.conns.window.send(&Request::numbered(session, Act::SetParent(None)));
        }
    }

    /// The parent a session opened beside the focused pane takes: the focused pane's session,
    /// or the topmost of its ancestors that this window shows.
    pub(super) fn group_here(&self) -> Option<String> {
        self.group_of(self.panes.focus)
    }

    /// The parent a session opened beside pane `id` takes: its session, or the topmost of its
    /// ancestors that this window shows.
    pub(super) fn group_of(&self, id: PaneId) -> Option<String> {
        let mut at = Some(self.panes.all.get(&id)?.name.clone()).filter(|n| !n.is_empty())?;
        let mut top = at.clone();
        for _ in 0..self.sidebar.list.sessions.len() {
            let Some(parent) = self.sidebar.list.parent_name(&at) else { break };
            if self.pane_showing(&parent).is_some() {
                top.clone_from(&parent);
            }
            at = parent;
        }
        Some(top)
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
        if let Some(moved) = self.sidebar.list.move_by(&name, by) {
            self.ask_moved(&moved);
            self.sidebar.list.side_follow();
            self.changed();
        }
    }

    /// Whether the point is on the list's right edge, or `slop` columns from it.
    pub(super) fn edge_at(&self, (x, y): (f64, f64), slop: usize) -> bool {
        if self.styled() {
            let edge = self.docked_width();
            return edge > 0.0 && y * self.shared.scale >= self.bar_height() as f64 && (x - edge as f64 / self.shared.scale).abs() <= 3.0 + 7.0 * slop as f64;
        }
        let cols = self.side_cols();
        let row = (y * self.shared.scale - self.side_origin().1 as f64) / self.shared.fonts.cell_height as f64;
        let col = self.side_col(x);
        cols > 0 && row >= 0.0 && col >= 0.0 && (col as usize).abs_diff(cols - 1) <= slop && (slop > 0 || self.before_terminal_text(x, cols))
    }

    /// The edge dragged across: the list follows, the session keeps its size until let go.
    pub(super) fn edge_drag_to(&mut self, (x, _): (f64, f64)) {
        if self.styled() {
            let most = (self.side_space() / self.shared.scale as f32).floor().clamp(184.0, 440.0);
            self.shared.config.ui_sidebar_width = (x as f32).round().clamp(184.0, most);
            return self.changed();
        }
        let most = 60.0_f64.min(self.side_room() as f64).max(16.0);
        self.shared.config.sidebar_width = (self.side_col(x) + 0.5).round().clamp(16.0, most) as f32;
        self.changed();
    }

    /// The edge let go: the session takes the rest, and the width is written down.
    pub(super) fn edge_done(&mut self) {
        self.pointer.grab = None;
        self.fit();
        let (key, width) = if self.styled() {
            ("ui.sidebar_width", self.shared.config.ui_sidebar_width)
        } else {
            ("sessions.sidebar_width", self.shared.config.sidebar_width)
        };
        self.shared.write_setting(key, width as i64);
        self.changed();
    }

    /// A press on the sidebar's cell: the keys come to it, and a session pressed is shown here.
    pub(super) fn side_tap(&mut self, point: SidePoint) {
        let hit = self.side_hit(point);
        let how = self.side_press();
        self.keys_away();
        self.sidebar.focused = true;
        if let Some(choice) = self.sidebar.list.side_press(hit, how) {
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
        self.sidebar.drawer = self.docked_width() == 0.0;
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
        self.sending.give_up();
        self.sidebar.list.choose_current();
        self.changed();
    }

    /// What was chosen on the list: as on the list over the window, but the list stays.
    pub(super) fn side_choose(&mut self, choice: picker::Choice) {
        use picker::Choice;
        if self.send_choice(&choice) {
            return self.follow_browse();
        }
        match choice {
            Choice::Close => self.side_unfocus(),
            Choice::Attach(name) if name == self.pane().name => self.side_unfocus(),
            c @ (Choice::Attach(_) | Choice::New(_) | Choice::Open(_) | Choice::OpenAll(_) | Choice::Beside(_)) => {
                self.side_unfocus();
                self.choose(c);
            }
            Choice::Settings => self.open_settings(),
            Choice::Help => self.open_help(),
            Choice::Remote => self.open_remote(),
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
                if let Some(choice) = self.sidebar.list.key(event, &m) {
                    self.side_choose(choice);
                }
                self.follow_browse();
            }
        }
        self.changed();
    }

    /// The sessions tab returns to the workbench in slc mode and focuses the list elsewhere.
    pub(super) fn page_left(&mut self) {
        if self.page.as_ref().is_some_and(|p| p.tab == picker::Tab::Sessions) {
            self.page = None;
            self.set_title();
            self.perform(bindings::Action::Sessions);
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
        page.style = self.shared.config.style;
        page.set_keymap(&self.shared.config.keys);
        page.set_appearance(self.shared.config.appearance);
        page.show(tab);
        self.page = Some(page);
        self.set_title();
        self.changed();
    }

    /// Startup needs an unattached session. After removal, prefer one but share a
    /// session already on screen before starting another shell.
    pub(super) fn go_recent(&mut self, gone: Option<&str>) {
        let sessions = &self.sidebar.list.sessions;
        let at = gone.and_then(|name| sessions.iter().position(|s| s.name == name).or_else(|| self.went.iter().find(|(n, _)| n == name).map(|(_, at)| *at)));
        let pick = |shared: bool| {
            let eligible = |s: &&proto::SessionInfo| s.ended.is_none() && (shared || s.attached == 0) && !self.shows(&s.name) && Some(s.name.as_str()) != gone;
            if let Some(at) = at {
                let (before, after) = sessions.split_at(at.min(sessions.len()));
                after.iter().chain(before.iter().rev()).find(eligible)
            } else {
                sessions.iter().filter(eligible).max_by_key(|s| s.used_ms)
            }
        };
        let recent = pick(false).or_else(|| gone.and_then(|_| pick(true))).map(|s| s.name.clone());
        self.page = None;
        match recent {
            Some(name) => self.show_here(name),
            None => {
                let (size, cwd) = (self.grid_of(self.panes.focus), self.cwd());
                self.show_session(Request::New { name: None, size, cwd, command: Vec::new() });
            }
        }
        self.set_title();
    }

    /// The sessions running whose rows are drawn, in the list's order: goes to another by `by`
    /// from the one shown.
    pub(super) fn step_session(&mut self, by: isize) {
        let running: Vec<String> = self.sidebar.list.running_drawn();
        if running.is_empty() {
            return;
        }
        let at = running.iter().position(|n| *n == self.pane().name).map_or(0, |i| i as isize);
        let to = (at + by).rem_euclid(running.len() as isize) as usize;
        self.choose(picker::Choice::Attach(running[to].clone()));
        self.sidebar.list.side_follow();
    }
}
