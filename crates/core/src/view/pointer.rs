//! The mouse: what is under it, selecting, links, the menu, and clicks a program asked for.

use super::*;

/// What presses and drags: the pointer, or a finger, which takes things from further and moves
/// further before it drags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    Pointer,
    Finger,
}

impl By {
    /// `pointer` or `finger`, whichever this is.
    pub(super) fn of<T>(self, pointer: T, finger: T) -> T {
        match self {
            Self::Pointer => pointer,
            Self::Finger => finger,
        }
    }
}

/// Something held down and dragged: what the pointer or a finger moves until let go.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Grab {
    /// A pane's scrollbar's thumb, this far below its top (buffer pixels).
    Bar(PaneId, f32),
    /// The thumb of the bar along a pane's bottom, this far right of its left.
    Along(PaneId, f32),
    /// The list's right edge.
    Edge,
    /// The left button over a pane's screen, selecting.
    Select(PaneId),
    /// A button the program in a pane hears of.
    Mouse(PaneId, mouse::Button),
    /// A border between panes: its split's place in the tree, the child before it, and how far
    /// from its line it is held (buffer pixels).
    Border { node: Vec<usize>, after: usize, offset: f32 },
    /// A pane's header pressed where, not yet moved far enough to drag the pane.
    Header(PaneId, (f64, f64)),
    /// A pane dragged by its header, over a surface point, to dock where it is let go.
    Dock { pane: PaneId, at: (f64, f64), by: By },
    /// A running session pressed in the sidebar where, not yet moved far enough to drag it:
    /// let go there, it is shown.
    Session { name: String, from: (f64, f64), by: By },
    /// A session dragged from the sidebar, over a surface point: to the place among the others,
    /// or onto the panes, where it is let go.
    Reorder { name: String, at: (f64, f64), by: By },
    /// One of the bars a colour is chosen on in the settings: lightness, chroma, hue.
    ColorBar(usize),
}

/// What a press lands on, drawn lifted while the pointer is over it or a press holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Target {
    Top(TopButton),
    Palette(usize),
    Side(picker::Hit),
    Picker(picker::Hit),
}

/// The pointer over the window, and what it or a finger holds: where it is and what it looks
/// like, what it is over and what a press holds, the menu up, and what is dragged.
#[derive(Default)]
pub(super) struct PointerState {
    pub(super) at: (f64, f64),
    pub(super) shape: PointerShape,
    /// What the pointer is over, what a press (the pointer's or a finger's) holds, and the
    /// topbar tooltip's hold and whether it shows.
    pub(super) hover: Option<Target>,
    pub(super) pressed: Option<Target>,
    pub(super) tip: Option<(u64, bool)>,
    /// When and where the last click was, and how many came in a row there.
    pub(super) last_click: Option<(std::time::Instant, selection::Point, u8)>,
    /// The menu up after a hold or a right click, and the press on it (an item, or beside it)
    /// waiting for its release.
    pub(super) menu: Option<context_menu::Menu>,
    pub(super) menu_press: Option<Option<context_menu::Item>>,
    /// Held down and being dragged.
    pub(super) grab: Option<Grab>,
    /// When a border was last pressed, and which: pressed again soon, its split is made even.
    pub(super) border_pressed: Option<(std::time::Instant, Vec<usize>, usize)>,
    /// When a header was last pressed, and whose: pressed again soon, the pane shows alone.
    pub(super) header_pressed: Option<(std::time::Instant, PaneId)>,
}

impl PointerState {
    /// Pane `id` closed: what was held of it (its scrollbars, a selection, a button its program
    /// hears of) is let go.
    pub(super) fn pane_closed(&mut self, id: PaneId) {
        self.grab.take_if(|g| matches!(g, Grab::Bar(p, _) | Grab::Along(p, _) | Grab::Select(p) | Grab::Mouse(p, _) if *p == id));
    }
}

impl View {
    /// A press on a context line: taken by it. A pane's line gives that pane the keys, and the
    /// button of an ended session's clears it away.
    fn context_press(&mut self, at: (f64, f64)) -> bool {
        let lines = self.context_lines(&self.arrangement());
        let Some(ShownLine { pane, context, labels: line }) = lines.iter().find(|l| self.inside(at, l.labels[0].rect)) else { return false };
        let dismiss = context.tone == Tone::Ended && line.get(2).is_some_and(|b| self.inside(at, b.rect));
        match *pane {
            Some(id) if dismiss => self.dismiss_pane(id),
            Some(id) => self.focus_pane(id),
            None => {}
        }
        true
    }

    /// Whether a context line is shown at a surface point.
    pub(super) fn on_context_line(&self, at: (f64, f64)) -> bool {
        self.context_lines(&self.arrangement()).iter().any(|l| self.inside(at, l.labels[0].rect))
    }

    /// What a press at a surface point would land on, as the presses find it.
    pub(super) fn target_at(&self, at: (f64, f64)) -> Option<Target> {
        if self.pointer.menu.is_some() {
            return None;
        }
        if let Some(bar) = self.topbar()
            && self.inside(at, bar.words[0].rect)
        {
            return bar.buttons.iter().find(|(_, l)| self.inside(at, l.rect)).map(|(b, _)| Target::Top(*b));
        }
        if self.palette.is_some() {
            return self.palette_rows()?.into_iter().find(|(_, l)| self.inside(at, l[0].rect)).map(|(i, _)| Target::Palette(i));
        }
        if self.pane().command_history.is_some() {
            return None;
        }
        if let Some((row, col)) = self.side_cell(at) {
            return self.sidebar.list.side_hit_at(row, col, self.side_shown() as u16, self.full_grid().rows).map(Target::Side);
        }
        let page = self.page.as_ref()?;
        let l = self.cell_grid();
        let row = (at.1 * self.shared.scale - l.origin.1 as f64) / l.cell.1 as f64;
        let col = ((at.0 * self.shared.scale - l.origin.0 as f64) / l.cell.0 as f64).max(0.0);
        let grid = self.full_grid();
        (row >= 0.0).then(|| page.hit_at(row as usize, col as usize, grid.cols, grid.rows)).flatten().map(Target::Picker)
    }

    /// What the pointer is over and what a press holds: drawn again when they change, the
    /// tooltip waited for anew on another topbar button.
    pub(super) fn set_hover(&mut self, hover: Option<Target>, pressed: Option<Target>) {
        if hover != self.pointer.hover {
            self.pointer.tip = None;
            if let Some(Target::Top(_)) = hover {
                self.holds += 1;
                self.pointer.tip = Some((self.holds, false));
                self.shared.out.push(Effect::Hold { id: TIP, hold: self.holds, after: TIP_AFTER });
            }
        }
        if (hover, pressed) != (self.pointer.hover, self.pointer.pressed) {
            (self.pointer.hover, self.pointer.pressed) = (hover, pressed);
            self.changed();
        }
    }

    /// The pointer's hover and press followed: during a drag (selecting, the scrollbars, the
    /// list's edge, a program's) it is over nothing.
    fn follow_pointer(&mut self, at: (f64, f64), kind: Pointer) {
        let dragging = self.pointer.grab.is_some();
        match kind {
            Pointer::Leave => self.set_hover(None, None),
            Pointer::Press(Some(mouse::Button::Left)) => {
                let target = self.target_at(at);
                self.set_hover(target, target);
            }
            Pointer::Release(_) => {
                let target = self.target_at(at);
                self.set_hover(target, None);
            }
            Pointer::Motion | Pointer::Over => {
                let target = self.target_at(at).filter(|_| !dragging);
                self.set_hover(target, self.pointer.pressed.filter(|p| Some(*p) == target));
            }
            _ => {}
        }
    }

    /// The menu at a surface point: the link there, the selection, what is always there, and
    /// the panes' (the master, closing) when there are more than one.
    pub(super) fn show_menu(&mut self, at: (f64, f64), link: Option<links::Link>) {
        let mut items: Vec<context_menu::Item> = link.map(context_menu::Item::OpenLink).into_iter().collect();
        let pane = self.pane();
        if pane.selection.zip(pane.screen.as_ref()).is_some_and(|(sel, s)| !sel.text(s).is_empty()) {
            items.push(context_menu::Item::Copy);
        }
        items.extend([
            context_menu::Item::Paste,
            context_menu::Item::NewWindow,
            context_menu::Item::Split,
            context_menu::Item::SplitRight,
            context_menu::Item::SplitDown,
        ]);
        if self.panes.all.len() > 1 {
            items.extend(self.panes.tree.master().map(|_| context_menu::Item::Promote));
            if !self.narrow() {
                items.push(if self.panes.zoomed { context_menu::Item::Unzoom } else { context_menu::Item::Zoom });
            }
            items.push(context_menu::Item::ClosePane);
        }
        self.menu_over(at, items);
    }

    /// The menu of the session at `at` in the sidebar, when there is one: renaming it, ending it
    /// while it runs or taking it off the list once it ended, showing it in a new window or
    /// beside the focused pane while it runs, taking its pane out of a split window, and folding
    /// its group. On one of those marked, ending them all, and opening or moving those that run
    /// in a new window.
    pub(super) fn side_menu(&mut self, at: (f64, f64)) -> bool {
        let Some((row, col)) = self.side_cell(at) else { return false };
        let (cols, rows) = (self.side_shown() as u16, self.full_grid().rows);
        let Some(s) = self.sidebar.list.side_session_at(row, col, cols, rows) else { return false };
        let name = s.name.clone();
        if self.sidebar.list.marked().contains(&name) {
            let mut items = vec![context_menu::Item::EndSessions(self.sidebar.list.marked().to_vec())];
            let running = self.sidebar.list.marked_running();
            if !running.is_empty() {
                items.extend([context_menu::Item::OpenMarked(running.clone()), context_menu::Item::MoveMarked(running)]);
            }
            self.menu_over(at, items);
            return true;
        }
        let mut items = vec![context_menu::Item::RenameSession(name.clone())];
        if s.ended.is_some() {
            items.push(context_menu::Item::RemoveSession(name.clone()));
        } else {
            items.push(context_menu::Item::EndSession(name.clone()));
            items.push(context_menu::Item::OpenWindow(name.clone()));
            if name != self.pane().name {
                items.push(context_menu::Item::OpenBeside(name.clone()));
            }
            if self.pane_showing(&name).is_none() {
                items.push(context_menu::Item::ShowHere(name.clone()));
            }
        }
        if self.panes.all.len() > 1 && self.pane_showing(&name).is_some() {
            items.push(context_menu::Item::TakeOut(name.clone()));
        }
        if let Some(folded) = self.sidebar.list.group(&name) {
            items.push(context_menu::Item::Fold(name, !folded));
        }
        self.menu_over(at, items);
        true
    }

    /// Whether a session of the sidebar is at `at`.
    pub(super) fn side_session(&self, at: (f64, f64)) -> bool {
        let (cols, rows) = (self.side_shown() as u16, self.full_grid().rows);
        self.side_cell(at).is_some_and(|(row, col)| self.sidebar.list.side_session_at(row, col, cols, rows).is_some())
    }

    fn menu_over(&mut self, at: (f64, f64), items: Vec<context_menu::Item>) {
        let (bw, bh) = self.buffer_size();
        let s = self.shared.scale as f32;
        let cell = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        self.pointer.menu = Some(context_menu::Menu::at(items, (at.0 as f32 * s, at.1 as f32 * s), cell, (bw as f32, bh as f32), self.bar_height(), s));
        self.changed();
    }

    pub(super) fn menu_item_at(&self, at: (f64, f64)) -> Option<context_menu::Item> {
        let s = self.shared.scale as f32;
        self.pointer.menu.as_ref()?.hit((at.0 as f32 * s, at.1 as f32 * s)).cloned()
    }

    /// An item of the menu done, or (none) the menu put away with the selection.
    pub(super) fn menu_do(&mut self, item: Option<context_menu::Item>) {
        self.pointer.menu = None;
        match item {
            Some(context_menu::Item::OpenLink(link)) => self.open_link(&link),
            Some(context_menu::Item::Copy) => {
                let (pane, shared) = self.parts();
                pane.copy_selection(shared);
            }
            Some(context_menu::Item::Paste) => self.paste_clipboard(),
            Some(context_menu::Item::NewWindow) => self.pane_mut().ask_cwd(CwdFor::NewWindow),
            Some(context_menu::Item::Split) => self.split(Placement::Mode),
            Some(context_menu::Item::SplitRight) => self.split(Placement::Side(panes::Side::Right)),
            Some(context_menu::Item::SplitDown) => self.split(Placement::Side(panes::Side::Bottom)),
            Some(context_menu::Item::Promote) => self.rearrange(|tree, focus, _, _| tree.promote(focus)),
            Some(context_menu::Item::Zoom | context_menu::Item::Unzoom) => self.toggle_zoom(),
            Some(context_menu::Item::ClosePane) => self.close_focused(),
            Some(context_menu::Item::OpenBeside(name)) => self.open_beside(name),
            Some(context_menu::Item::ShowHere(name)) => {
                self.show_here(name);
                self.set_title();
            }
            Some(context_menu::Item::RenameSession(name)) => {
                self.side_focus();
                self.sidebar.list.rename(&name);
            }
            Some(context_menu::Item::EndSession(name) | context_menu::Item::RemoveSession(name)) => self.choose(picker::Choice::Kill(name)),
            Some(context_menu::Item::OpenWindow(name)) => self.choose(picker::Choice::Open(name)),
            Some(context_menu::Item::TakeOut(name)) => {
                if let Some(pane) = self.pane_showing(&name) {
                    self.close_said(pane);
                }
            }
            Some(context_menu::Item::Fold(name, folded)) => {
                if let Some(choice) = self.sidebar.list.fold(&name, folded) {
                    self.choose(choice);
                }
            }
            Some(context_menu::Item::EndSessions(names)) => {
                self.sidebar.list.unmark();
                self.choose(picker::Choice::KillAll(names));
            }
            Some(context_menu::Item::OpenMarked(names)) => {
                self.sidebar.list.unmark();
                self.open_window_of(&names);
            }
            Some(context_menu::Item::MoveMarked(names)) => {
                self.sidebar.list.unmark();
                self.move_to_window(&names);
            }
            None => {}
        }
        self.pane_mut().selection = None;
        self.changed();
    }

    pub(super) fn select_from(&mut self, at: (f64, f64), unit: selection::Unit) {
        self.pane_mut().selection = self.cell_at(self.panes.focus, at).map(|cell| selection::Selection::new(cell, unit));
        self.changed();
    }

    /// The selection followed to a surface point, in the pane it is being made in.
    pub(super) fn select_to(&mut self, at: (f64, f64)) {
        let id = if let Some(Grab::Select(id)) = self.pointer.grab { id } else { self.panes.focus };
        let Some(cell) = self.cell_at(id, at) else { return };
        if let Some(sel) = self.panes.all.get_mut(&id).and_then(|p| p.selection.as_mut())
            && sel.head != cell
        {
            sel.head = cell;
            self.changed();
        }
    }

    /// A click on the screen: a selection by characters, words or lines as the clicks come.
    fn click(&mut self, at: (f64, f64)) {
        let Some(cell) = self.cell_at(self.panes.focus, at) else { return };
        let now = std::time::Instant::now();
        let count = match self.pointer.last_click {
            Some((t, was, n)) if was == cell && now.duration_since(t).as_millis() < 400 => n % 3 + 1,
            _ => 1,
        };
        self.pointer.last_click = Some((now, cell, count));
        let unit = [selection::Unit::Char, selection::Unit::Word, selection::Unit::Line][count as usize - 1];
        self.select_from(at, unit);
        self.pointer.grab = Some(Grab::Select(self.panes.focus));
    }

    /// A selection made: it is the primary selection, for a middle click to paste.
    pub(super) fn selected(&mut self) {
        let (pane, shared) = self.parts();
        pane.selected(shared);
    }

    /// Tells the program in pane `id` of the mouse when it asked and Shift is not held; false
    /// otherwise.
    pub(super) fn report(&mut self, id: PaneId, button: mouse::Button, event: mouse::Event, at: (f64, f64)) -> bool {
        let screen = self.panes.all.get(&id).and_then(|p| p.screen.as_ref());
        let Some(modes) = screen.map(|s| s.modes).filter(|m| m.mouse && self.page.is_none() && !self.modifiers.shift) else {
            return false;
        };
        let Some(cell) = self.mouse_at(id, at) else { return false };
        let m = mouse::Mods { shift: false, alt: self.modifiers.alt, ctrl: self.modifiers.ctrl };
        match mouse::encode(button, event, cell, m, &modes) {
            Some(bytes) => {
                if let Some(pane) = self.panes.all.get_mut(&id) {
                    pane.send(Request::Input(bytes));
                }
                true
            }
            None => event != mouse::Event::Press,
        }
    }

    /// The link of pane `id` at a surface point.
    pub(super) fn link_at(&self, id: PaneId, at: (f64, f64)) -> Option<links::Link> {
        let screen = self.panes.all[&id].screen.as_ref()?;
        links::at(screen, self.cell_at(id, at)?, &self.ground(id), &|path| path.exists())
    }

    /// Where a path written in pane `id`'s session's text is looked for: its folder and the top
    /// of that folder's git tree. Under ssh the folder is this machine's and the text another's.
    pub(super) fn ground(&self, id: PaneId) -> links::Ground {
        let info = self.info_of(id);
        let away = info.and_then(|s| s.program.as_deref()).is_some_and(|p| matches!(p, "ssh" | "mosh" | "mosh-client"));
        let folder = info.and_then(|s| s.cwd.as_deref()).filter(|_| !away).map(std::path::PathBuf::from);
        let top = folder.as_deref().and_then(crate::worktree::tree).map(|tree| tree.root).filter(|root| Some(root) != folder.as_ref());
        links::Ground { home: std::env::home_dir(), bases: folder.into_iter().chain(top).collect() }
    }

    /// The pane under a surface point, when the list does not lie over it there.
    pub(super) fn pane_under(&self, at: (f64, f64)) -> Option<PaneId> {
        self.pane_at(at).filter(|_| self.side_cell(at).is_none())
    }

    /// The pane whose screen is under a surface point, below its header, when the list does not
    /// lie over it there.
    fn screen_under(&self, at: (f64, f64)) -> Option<PaneId> {
        let id = self.pane_under(at)?;
        let body = self.arrangement().tile(id).body;
        self.inside(at, body).then_some(id)
    }

    /// The link under the pointer is underlined, in the pane it is over: looked for when the
    /// pointer comes to another cell, not while it selects or a program has the mouse.
    fn follow_link(&mut self, at: (f64, f64)) {
        let id = self.screen_under(at);
        let others: Vec<PaneId> = self.panes.all.iter().filter(|(p, pane)| Some(**p) != id && pane.link_cell.is_some()).map(|(p, _)| *p).collect();
        for other in others {
            self.set_link_under(other, None, None);
        }
        let Some(id) = id else { return };
        let pane = &self.panes.all[&id];
        let asked = pane.screen.as_ref().is_some_and(|s| s.modes.mouse) && !self.modifiers.ctrl;
        let selecting = matches!(self.pointer.grab, Some(Grab::Select(_)));
        let browsed = id == self.panes.focus && self.sidebar.browse.is_some();
        let cell = self.cell_at(id, at).filter(|_| self.page.is_none() && !browsed && !selecting && !asked);
        if cell == pane.link_cell {
            return;
        }
        let on = |link: &links::Link| cell.is_some_and(|c| link.cells.contains(&c));
        let link = match self.panes.all.get_mut(&id).and_then(|p| p.link_under.take()) {
            Some(link) if on(&link) => Some(link),
            _ => cell.and_then(|_| self.link_at(id, at)),
        };
        self.set_link_under(id, link, cell);
    }

    pub(super) fn set_link_under(&mut self, id: PaneId, link: Option<links::Link>, cell: Option<(usize, usize)>) {
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        pane.link_cell = cell;
        if link != pane.link_under {
            pane.link_under = link;
            self.changed();
        }
    }

    pub(super) fn open_link(&mut self, link: &links::Link) {
        self.shared.open_at(&link.target, link.place);
    }

    /// A click or a tap at a surface point: on the page, a choice.
    pub(super) fn tap(&mut self, (x, y): (f64, f64)) {
        if let Some(id) = self.badge_at((x, y)) {
            self.focus_pane(id);
            return self.go_to_bottom(id);
        }
        if let Some((row, col)) = self.side_cell((x, y)) {
            return self.side_tap(row, col);
        }
        if self.page.is_none() {
            if self.sidebar.focused {
                return self.side_unfocus();
            }
            if self.context_press((x, y)) {
                return;
            }
        }
        let l = self.cell_grid();
        let row = ((y * self.shared.scale - l.origin.1 as f64) / l.cell.1 as f64).floor();
        let col = ((x * self.shared.scale - l.origin.0 as f64) / l.cell.0 as f64).floor().max(0.0) as usize;
        let (grid, shift) = (self.full_grid(), self.modifiers.shift);
        let Some(page) = &mut self.page else { return };
        if row < 0.0 {
            return;
        }
        if let Some(choice) = page.tap(row as usize, col, grid.cols, grid.rows, shift) {
            self.choose(choice);
        }
        self.page_left();
        self.preview_kept();
        self.changed();
    }

    /// A bar of the colour being chosen in the settings dragged: its value at the column under
    /// surface x, kept within the bar.
    fn color_bar_drag_to(&mut self, bar: usize, x: f64) {
        let l = self.cell_grid();
        let col = ((x * self.shared.scale - l.origin.0 as f64) / l.cell.0 as f64).floor().max(0.0) as usize;
        let grid = self.full_grid();
        let Some(page) = &mut self.page else { return };
        if let Some(choice) = page.drag_bar(bar, col, grid.cols, grid.rows) {
            self.choose(choice);
        }
        self.preview_kept();
        self.changed();
    }

    /// The pointer at a surface point: pressed, moved, let go or turned, with the modifiers held
    /// as it was.
    pub fn pointer(&mut self, position: (f64, f64), kind: Pointer, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.pointer.at = position;
        self.follow_pointer(position, kind);
        if matches!(kind, Pointer::Axis { .. }) && self.pointer.menu.take().is_some() {
            self.changed();
        }
        match kind {
            Pointer::Press(Some(b)) => self.press(b, position),
            Pointer::Leave => {
                let lit: Vec<PaneId> = self.panes.all.keys().copied().collect();
                for id in lit {
                    self.set_link_under(id, None, None);
                }
            }
            Pointer::Press(None) | Pointer::Over => {}
            Pointer::Motion => self.pointer_moved(position),
            Pointer::Release(b) => self.release(b, position),
            Pointer::Axis { horizontal, vertical, discrete } => self.wheel(position, horizontal, vertical, discrete),
        }
        self.shape_pointer(position, kind);
    }

    /// The pointer looks like what a press there would drag: a border between panes or the
    /// list's edge, under it or held.
    fn shape_pointer(&mut self, position: (f64, f64), kind: Pointer) {
        let along = |line: Rect| if line.w <= line.h { PointerShape::Columns } else { PointerShape::Rows };
        let shape = match &self.pointer.grab {
            Some(Grab::Edge) => PointerShape::Columns,
            Some(Grab::Border { node, after, .. }) => {
                let borders = self.arranged().borders;
                borders.iter().find(|b| b.node == *node && b.after == *after).map_or(self.pointer.shape, |b| along(b.line))
            }
            Some(_) => PointerShape::Usual,
            None if matches!(kind, Pointer::Leave) => PointerShape::Usual,
            None if self.page.is_none() && self.edge_at(position, 0) => PointerShape::Columns,
            None => self.border_at(position, By::Pointer).map_or(PointerShape::Usual, |b| along(b.line)),
        };
        if shape != self.pointer.shape {
            self.pointer.shape = shape;
            self.shared.out.push(Effect::Pointer(shape));
        }
    }

    /// The pointer moved: what it holds follows it, else the program under it hears of it when
    /// it asked, and a link there is underlined.
    fn pointer_moved(&mut self, position: (f64, f64)) {
        let (id, held) = match self.pointer.grab {
            Some(Grab::Edge) => return self.edge_drag_to(position),
            Some(Grab::Bar(..)) => return self.bar_drag_to(position.1),
            Some(Grab::Along(..)) => return self.along_drag_to(position.0),
            Some(Grab::Border { .. }) => return self.border_drag_to(position),
            Some(Grab::Header(..) | Grab::Dock { .. }) => return self.dock_drag_to(position),
            Some(Grab::Session { .. } | Grab::Reorder { .. }) => return self.reorder_drag_to(position),
            Some(Grab::ColorBar(bar)) => return self.color_bar_drag_to(bar, position.0),
            Some(Grab::Mouse(id, b)) => (Some(id), b),
            Some(Grab::Select(id)) => (Some(id), mouse::Button::None),
            None => (self.screen_under(position), mouse::Button::None),
        };
        if let Some(id) = id {
            let cell = self.mouse_at(id, position);
            if cell != self.panes.all[&id].mouse_cell && self.report(id, held, mouse::Event::Motion, position) {
                if let Some(pane) = self.panes.all.get_mut(&id) {
                    pane.mouse_cell = cell;
                }
            } else if matches!(self.pointer.grab, Some(Grab::Select(_))) {
                self.select_to(position);
            }
        }
        self.follow_link(position);
    }

    /// A button let go: what it held is done with.
    fn release(&mut self, b: Option<mouse::Button>, position: (f64, f64)) {
        match self.pointer.grab {
            Some(Grab::ColorBar(_)) => {
                self.pointer.grab = None;
                self.changed();
            }
            Some(Grab::Header(..)) => self.pointer.grab = None,
            Some(Grab::Session { from, by: By::Pointer, .. }) => {
                self.pointer.grab = None;
                if let Some((row, col)) = self.side_cell(from) {
                    self.side_tap(row, col);
                }
            }
            Some(Grab::Mouse(id, held)) if b == Some(held) => {
                self.pointer.grab = None;
                self.report(id, held, mouse::Event::Release, position);
            }
            Some(Grab::Select(id)) if b == Some(mouse::Button::Left) => {
                self.pointer.grab = None;
                let Some(pane) = self.panes.all.get_mut(&id) else { return };
                if pane.selection.is_some_and(|s| s.unit == selection::Unit::Char && s.anchor == s.head) {
                    pane.selection = None;
                    self.changed();
                } else {
                    pane.selected(&mut self.shared);
                }
            }
            _ => {
                self.let_go();
            }
        }
    }

    /// A grab of the layout or the list let go of, by the pointer or a finger: what was dragged
    /// is dropped where it is. False when the grab is none of those.
    pub(super) fn let_go(&mut self) -> bool {
        match self.pointer.grab {
            Some(Grab::Edge) => self.edge_done(),
            Some(Grab::Bar(..) | Grab::Along(..)) => {
                self.pointer.grab = None;
                self.changed();
            }
            Some(Grab::Border { .. }) => self.border_done(),
            Some(Grab::Dock { .. }) => self.dock_done(),
            Some(Grab::Session { .. }) => self.pointer.grab = None,
            Some(Grab::Reorder { .. }) => self.reorder_done(),
            _ => return false,
        }
        true
    }

    /// The wheel turned: the list under the pointer, else the pane under it, which keeps the
    /// keys where they were.
    fn wheel(&mut self, position: (f64, f64), horizontal: f64, vertical: f64, discrete: i32) {
        if self.page.is_some() {
            let lines = self.wheel_lines(vertical, discrete);
            if let Some(page) = &mut self.page {
                page.scroll(lines);
            }
            return self.changed();
        }
        if self.side_cell(position).is_some() {
            let lines = self.wheel_lines(vertical, discrete);
            self.sidebar.list.scroll_side(lines);
            return self.changed();
        }
        let id = self.pane_under(position).unwrap_or(self.panes.focus);
        let max = self.max_hscroll_of(id);
        if max > 0.0 && (horizontal != 0.0 || self.modifiers.shift) {
            // Sideways, or Shift and the wheel, along the long lines.
            let by = if horizontal != 0.0 { horizontal } else { vertical } * self.shared.scale;
            if let Some(pane) = self.panes.all.get_mut(&id) {
                pane.hscroll.jump(by, max);
            }
            return self.changed();
        }
        let lines = self.wheel_lines(vertical, discrete);
        self.scroll(id, lines, position);
    }

    /// A mouse button pressed: on what the window draws over the session first, else to the
    /// session (as a click or a report the program asked for).
    fn press(&mut self, b: mouse::Button, position: (f64, f64)) {
        // One thing is held at a time: a button the program heard pressed hears it let go
        // before another press takes the grab.
        if let Some(Grab::Mouse(id, held)) = self.pointer.grab.take_if(|g| matches!(g, Grab::Mouse(..))) {
            self.report(id, held, mouse::Event::Release, position);
        }
        self.end_layout_grab();
        if self.pointer.menu.is_some() {
            let item = self.menu_item_at(position);
            self.menu_do(item);
            return;
        }
        let left = b == mouse::Button::Left;
        if left && self.bar_press(position) {
            return;
        }
        if self.palette.is_some() {
            if left {
                self.palette_press(position);
            }
            return;
        }
        if self.pane().command_history.is_some() {
            if left {
                self.history_press(position);
            }
            return;
        }
        if left && self.badge_at(position).is_none() && (self.bar_grab(position) || self.along_grab(position)) {
            return;
        }
        if self.page.is_none() && left && self.edge_press(position, 0) {
            return;
        }
        if let Some((row, col)) = self.side_cell(position) {
            // On macOS Ctrl and the left button are the right one.
            let b = if cfg!(target_os = "macos") && left && self.modifiers.ctrl { mouse::Button::Right } else { b };
            match b {
                // A running session is held: let go, it is shown; dragged, it moves.
                mouse::Button::Left => match self.side_running_at(position).filter(|_| self.side_press() == picker::Press::Plain) {
                    Some(name) => self.pointer.grab = Some(Grab::Session { name, from: position, by: By::Pointer }),
                    None => self.side_tap(row, col),
                },
                mouse::Button::Right => drop(self.side_menu(position)),
                _ => {}
            }
            return;
        }
        // The first press while the list has the keys only gives them back.
        if self.sidebar.focused && self.page.is_none() {
            self.side_unfocus();
            return;
        }
        if (left && self.border_press(position, By::Pointer)) || self.header_press(position, left) {
            return;
        }
        if self.page.is_none() && left && self.context_press(position) {
            return;
        }
        if self.page.is_none() && self.badge_at(position).is_some() {
            if left {
                self.tap(position);
            }
            return;
        }
        // A press on another pane only gives it the keys: the program there hears nothing of it.
        if let Some(id) = self.pane_at(position).filter(|id| *id != self.panes.focus && self.page.is_none()) {
            self.focus_pane(id);
            return;
        }
        if self.page.is_some() {
            if left {
                let bar = match self.target_at(position) {
                    Some(Target::Picker(picker::Hit::Settings(crate::settings::Hit::Bar(bar, ..)))) => Some(bar),
                    _ => None,
                };
                self.tap(position);
                self.pointer.grab = bar.map(Grab::ColorBar);
            }
            return;
        }
        // A link opens on Ctrl+click even where the program takes the mouse: a click with Ctrl on
        // anything else goes to it as before.
        if left
            && self.modifiers.ctrl
            && self.pane().screen.as_ref().is_some_and(|s| s.modes.mouse)
            && let Some(link) = self.link_at(self.panes.focus, position)
        {
            return self.open_link(&link);
        }
        if self.report(self.panes.focus, b, mouse::Event::Press, position) {
            self.pointer.grab = Some(Grab::Mouse(self.panes.focus, b));
            return;
        }
        match b {
            mouse::Button::Left if self.modifiers.ctrl => {
                if let Some(link) = self.link_at(self.panes.focus, position) {
                    self.open_link(&link);
                }
            }
            mouse::Button::Left => self.click(position),
            mouse::Button::Middle => self.paste_primary(),
            mouse::Button::Right => {
                let link = self.link_at(self.panes.focus, position);
                self.show_menu(position, link);
            }
            _ => {}
        }
    }

    /// What the wheel moved, in lines: three a notch, else its pixels in rows.
    fn wheel_lines(&self, vertical: f64, discrete: i32) -> f64 {
        if discrete != 0 { discrete as f64 * 3.0 } else { vertical / (self.shared.fonts.cell_height as f64 / self.shared.scale) }
    }
}
