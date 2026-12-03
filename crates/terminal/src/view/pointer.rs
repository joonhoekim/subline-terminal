//! The mouse: what is under it, selecting, links, the menu, and clicks a program asked for.

use super::*;

impl View {
    /// A press on a context line: taken by it, the focused pane's ended session cleared away by
    /// its button.
    fn context_press(&mut self, at: (f64, f64)) -> bool {
        let lines = self.context_lines(&self.arrangement());
        let Some(ShownLine { pane, context, labels: line }) = lines.iter().find(|l| self.inside(at, l.labels[0].rect)) else { return false };
        if *pane == Some(self.focus) && context.tone == Tone::Ended && line.get(2).is_some_and(|b| self.inside(at, b.rect)) {
            self.dismiss();
        }
        true
    }

    /// What a press at a surface point would land on, as the presses find it.
    pub(super) fn target_at(&self, at: (f64, f64)) -> Option<Target> {
        if self.menu.is_some() {
            return None;
        }
        if let Some(bar) = self.topbar()
            && self.inside(at, bar.words[0].rect)
        {
            return bar.buttons.iter().find(|(_, l)| self.inside(at, l.rect)).map(|(b, _)| Target::Top(*b));
        }
        if self.commands.is_some() {
            return self.palette_rows()?.into_iter().find(|(_, l)| self.inside(at, l[0].rect)).map(|(i, _)| Target::Palette(i));
        }
        if self.pane().history.is_some() {
            return None;
        }
        if let Some((row, col)) = self.side_cell(at) {
            return self.list.side_hit_at(row, col, self.side_shown() as u16, self.full_grid().rows).map(Target::Side);
        }
        let picker = self.picker.as_ref()?;
        let l = self.layout();
        let row = (at.1 * self.shared.scale - l.origin.1 as f64) / l.cell.1 as f64;
        let col = ((at.0 * self.shared.scale - l.origin.0 as f64) / l.cell.0 as f64).max(0.0);
        let grid = self.full_grid();
        (row >= 0.0).then(|| picker.hit_at(row as usize, col as usize, grid.cols, grid.rows)).flatten().map(Target::Picker)
    }

    /// What the pointer is over and what a press holds: drawn again when they change, the
    /// tooltip waited for anew on another topbar button.
    pub(super) fn set_hover(&mut self, hover: Option<Target>, pressed: Option<Target>) {
        if hover != self.hover {
            self.tip = None;
            if let Some(Target::Top(_)) = hover {
                self.holds += 1;
                self.tip = Some((self.holds, false));
                self.shared.out.push(Effect::Hold { id: TIP, hold: self.holds, after: TIP_AFTER });
            }
        }
        if (hover, pressed) != (self.hover, self.pressed) {
            (self.hover, self.pressed) = (hover, pressed);
            self.changed();
        }
    }

    /// The pointer's hover and press followed: during a drag (selecting, the scrollbars, the
    /// list's edge, a program's) it is over nothing.
    fn follow_pointer(&mut self, at: (f64, f64), kind: Pointer) {
        let dragging = self.grab.is_some();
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
                self.set_hover(target, self.pressed.filter(|p| Some(*p) == target));
            }
            _ => {}
        }
    }

    /// The menu at a surface point: the link there, the selection, what is always there, and
    /// the panes' (the master, closing) when there are more than one.
    pub(super) fn show_menu(&mut self, at: (f64, f64), link: Option<links::Link>) {
        let mut items: Vec<menu::Item> = link.map(menu::Item::OpenLink).into_iter().collect();
        let pane = self.pane();
        if pane.selection.zip(pane.screen.as_ref()).is_some_and(|(sel, s)| !sel.text(s).is_empty()) {
            items.push(menu::Item::Copy);
        }
        items.extend([menu::Item::Paste, menu::Item::NewWindow, menu::Item::Split, menu::Item::SplitRight, menu::Item::SplitDown]);
        if self.panes.len() > 1 {
            items.extend(self.tree.master().map(|_| menu::Item::Promote));
            items.push(menu::Item::ClosePane);
        }
        self.menu_over(at, items);
    }

    /// The menu of the session at `at` in the sidebar, when there is one: renaming it, ending it
    /// while it runs or taking it off the list once it ended, and showing it beside the focused
    /// pane while it runs.
    pub(super) fn side_menu(&mut self, at: (f64, f64)) -> bool {
        let Some((row, col)) = self.side_cell(at) else { return false };
        let (cols, rows) = (self.side_shown() as u16, self.full_grid().rows);
        let Some(s) = self.list.side_session_at(row, col, cols, rows) else { return false };
        let name = s.name.clone();
        let mut items = vec![menu::Item::RenameSession(name.clone())];
        if s.ended.is_some() {
            items.push(menu::Item::RemoveSession(name));
        } else {
            items.push(menu::Item::EndSession(name.clone()));
            if name != self.pane().name {
                items.push(menu::Item::OpenBeside(name));
            }
        }
        self.menu_over(at, items);
        true
    }

    /// Whether a session of the sidebar is at `at`.
    pub(super) fn side_session(&self, at: (f64, f64)) -> bool {
        let (cols, rows) = (self.side_shown() as u16, self.full_grid().rows);
        self.side_cell(at).is_some_and(|(row, col)| self.list.side_session_at(row, col, cols, rows).is_some())
    }

    fn menu_over(&mut self, at: (f64, f64), items: Vec<menu::Item>) {
        let (bw, bh) = self.buffer_size();
        let s = self.shared.scale as f32;
        let cell = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        self.menu = Some(menu::Menu::at(items, (at.0 as f32 * s, at.1 as f32 * s), cell, (bw as f32, bh as f32), self.bar_height(), s));
        self.changed();
    }

    pub(super) fn menu_item_at(&self, at: (f64, f64)) -> Option<menu::Item> {
        let s = self.shared.scale as f32;
        self.menu.as_ref()?.hit((at.0 as f32 * s, at.1 as f32 * s)).cloned()
    }

    /// An item of the menu done, or (none) the menu put away with the selection.
    pub(super) fn menu_do(&mut self, item: Option<menu::Item>) {
        self.menu = None;
        match item {
            Some(menu::Item::OpenLink(link)) => self.open_link(&link),
            Some(menu::Item::Copy) => {
                let (pane, shared) = self.parts();
                pane.copy_selection(shared);
            }
            Some(menu::Item::Paste) => self.paste_clipboard(),
            Some(menu::Item::NewWindow) => self.pane_mut().ask_cwd(CwdFor::NewWindow),
            Some(menu::Item::Split) => self.split(Placement::Mode),
            Some(menu::Item::SplitRight) => self.split(Placement::Side(panes::Side::Right)),
            Some(menu::Item::SplitDown) => self.split(Placement::Side(panes::Side::Bottom)),
            Some(menu::Item::Promote) => self.rearrange(|tree, focus, _, _| tree.promote(focus)),
            Some(menu::Item::ClosePane) => self.close_focused(),
            Some(menu::Item::OpenBeside(name)) => self.open_beside(name),
            Some(menu::Item::RenameSession(name)) => {
                self.side_focus();
                self.list.rename(&name);
            }
            Some(menu::Item::EndSession(name) | menu::Item::RemoveSession(name)) => self.choose(picker::Choice::Kill(name)),
            None => {}
        }
        self.pane_mut().selection = None;
        self.changed();
    }

    pub(super) fn select_from(&mut self, at: (f64, f64), unit: selection::Unit) {
        self.pane_mut().selection = self.cell_at(self.focus, at).map(|cell| selection::Selection::new(cell, unit));
        self.changed();
    }

    /// The selection followed to a surface point, in the pane it is being made in.
    pub(super) fn select_to(&mut self, at: (f64, f64)) {
        let id = if let Some(Grab::Select(id)) = self.grab { id } else { self.focus };
        let Some(cell) = self.cell_at(id, at) else { return };
        if let Some(sel) = self.panes.get_mut(&id).and_then(|p| p.selection.as_mut())
            && sel.head != cell
        {
            sel.head = cell;
            self.changed();
        }
    }

    /// A click on the screen: a selection by characters, words or lines as the clicks come.
    fn click(&mut self, at: (f64, f64)) {
        let Some(cell) = self.cell_at(self.focus, at) else { return };
        let now = std::time::Instant::now();
        let count = match self.last_click {
            Some((t, was, n)) if was == cell && now.duration_since(t).as_millis() < 400 => n % 3 + 1,
            _ => 1,
        };
        self.last_click = Some((now, cell, count));
        let unit = [selection::Unit::Char, selection::Unit::Word, selection::Unit::Line][count as usize - 1];
        self.select_from(at, unit);
        self.grab = Some(Grab::Select(self.focus));
    }

    /// A selection made: it is the primary selection, for a middle click to paste.
    pub(super) fn selected(&mut self) {
        let (pane, shared) = self.parts();
        pane.selected(shared);
    }

    /// Tells the program in pane `id` of the mouse when it asked and Shift is not held; false
    /// otherwise.
    pub(super) fn report(&mut self, id: PaneId, button: mouse::Button, event: mouse::Event, at: (f64, f64)) -> bool {
        let screen = self.panes.get(&id).and_then(|p| p.screen.as_ref());
        let Some(modes) = screen.map(|s| s.modes).filter(|m| m.mouse && self.picker.is_none() && !self.modifiers.shift) else {
            return false;
        };
        let Some(cell) = self.mouse_at(id, at) else { return false };
        let m = mouse::Mods { shift: false, alt: self.modifiers.alt, ctrl: self.modifiers.ctrl };
        match mouse::encode(button, event, cell, m, &modes) {
            Some(bytes) => {
                if let Some(pane) = self.panes.get_mut(&id) {
                    pane.send(Request::Input(bytes));
                }
                true
            }
            None => event != mouse::Event::Press,
        }
    }

    pub(super) fn link_at(&self, at: (f64, f64)) -> Option<links::Link> {
        let screen = self.pane().screen.as_ref()?;
        links::at(screen, self.cell_at(self.focus, at)?, &self.ground(), &|path| path.exists())
    }

    /// Where a path written in the session's text is looked for: its folder and the top of
    /// that folder's git tree. Under ssh the folder is this machine's and the text another's.
    pub(super) fn ground(&self) -> links::Ground {
        let info = self.shown_info();
        let away = info.and_then(|s| s.program.as_deref()).is_some_and(|p| matches!(p, "ssh" | "mosh" | "mosh-client"));
        let folder = info.and_then(|s| s.cwd.as_deref()).filter(|_| !away).map(std::path::PathBuf::from);
        let top = folder.as_deref().and_then(crate::status::tree).map(|tree| tree.root).filter(|root| Some(root) != folder.as_ref());
        links::Ground { home: std::env::home_dir(), bases: folder.into_iter().chain(top).collect() }
    }

    /// The link under the pointer is underlined: looked for when the pointer comes to another
    /// cell, not while it selects or a program has the mouse.
    fn follow_link(&mut self, at: (f64, f64)) {
        let asked = self.pane().screen.as_ref().is_some_and(|s| s.modes.mouse) && !self.modifiers.ctrl;
        let selecting = matches!(self.grab, Some(Grab::Select(_)));
        let cell = self.cell_at(self.focus, at).filter(|_| self.picker.is_none() && self.browse.is_none() && !selecting && !asked);
        if cell == self.pane().link_cell {
            return;
        }
        let on = |link: &links::Link| cell.is_some_and(|c| link.cells.contains(&c));
        let link = match self.pane_mut().link_under.take() {
            Some(link) if on(&link) => Some(link),
            _ => cell.and_then(|_| self.link_at(at)),
        };
        self.set_link_under(link, cell);
    }

    pub(super) fn set_link_under(&mut self, link: Option<links::Link>, cell: Option<(usize, usize)>) {
        let pane = self.pane_mut();
        pane.link_cell = cell;
        if link != pane.link_under {
            pane.link_under = link;
            self.changed();
        }
    }

    pub(super) fn open_link(&mut self, link: &links::Link) {
        self.shared.open_at(&link.target, link.place);
    }

    /// A click or a tap at a surface point: on the picker, a choice.
    pub(super) fn tap(&mut self, (x, y): (f64, f64)) {
        if let Some(id) = self.badge_at((x, y)) {
            return self.go_to_bottom(id);
        }
        if let Some((row, col)) = self.side_cell((x, y)) {
            return self.side_tap(row, col);
        }
        if self.picker.is_none() {
            if self.side_focus {
                return self.side_unfocus();
            }
            if self.context_press((x, y)) {
                return;
            }
        }
        let l = self.layout();
        let row = ((y * self.shared.scale - l.origin.1 as f64) / l.cell.1 as f64).floor();
        let col = ((x * self.shared.scale - l.origin.0 as f64) / l.cell.0 as f64).floor().max(0.0) as usize;
        let (grid, shift) = (self.full_grid(), self.modifiers.shift);
        let Some(picker) = &mut self.picker else { return };
        if row < 0.0 {
            return;
        }
        if let Some(choice) = picker.tap(row as usize, col, grid.cols, grid.rows, shift) {
            self.choose(choice);
        }
        self.page_left();
        self.preview_kept();
        self.changed();
    }

    /// The pointer at a surface point: pressed, moved, let go or turned.
    pub fn pointer(&mut self, position: (f64, f64), kind: Pointer) {
        self.pointer_at = position;
        self.follow_pointer(position, kind);
        if matches!(kind, Pointer::Axis { .. }) && self.menu.take().is_some() {
            self.changed();
        }
        match kind {
            Pointer::Press(Some(b)) => self.press(b, position),
            Pointer::Leave => self.set_link_under(None, None),
            Pointer::Press(None) | Pointer::Over => {}
            Pointer::Motion => match self.grab {
                Some(Grab::Edge) => self.edge_drag_to(position),
                Some(Grab::Bar(..)) => self.bar_drag_to(position.1),
                Some(Grab::Along(..)) => self.along_drag_to(position.0),
                grab => {
                    let (id, held) = if let Some(Grab::Mouse(id, b)) = grab { (id, b) } else { (self.focus, mouse::Button::None) };
                    let cell = self.mouse_at(id, position);
                    if cell != self.panes[&id].mouse_cell && self.report(id, held, mouse::Event::Motion, position) {
                        if let Some(pane) = self.panes.get_mut(&id) {
                            pane.mouse_cell = cell;
                        }
                    } else if matches!(grab, Some(Grab::Select(_))) {
                        self.select_to(position);
                    }
                    self.follow_link(position);
                }
            },
            Pointer::Release(b) => match self.grab {
                Some(Grab::Edge) => self.edge_done(),
                Some(Grab::Bar(..) | Grab::Along(..)) => {
                    self.grab = None;
                    self.changed();
                }
                Some(Grab::Mouse(id, held)) if b == Some(held) => {
                    self.grab = None;
                    self.report(id, held, mouse::Event::Release, position);
                }
                Some(Grab::Select(_)) if b == Some(mouse::Button::Left) => {
                    self.grab = None;
                    let pane = self.pane_mut();
                    if pane.selection.is_some_and(|s| s.unit == selection::Unit::Char && s.anchor == s.head) {
                        pane.selection = None;
                        self.changed();
                    } else {
                        self.selected();
                    }
                }
                _ => {}
            },
            Pointer::Axis { vertical, discrete, .. } if self.side_cell(position).is_some() => {
                let lines = self.wheel_lines(vertical, discrete);
                self.list.scroll_side(lines);
                self.changed();
            }
            Pointer::Axis { horizontal, vertical, .. } if self.max_hscroll() > 0.0 && (horizontal != 0.0 || self.modifiers.shift) => {
                // Sideways, or Shift and the wheel, along the long lines.
                let by = if horizontal != 0.0 { horizontal } else { vertical } * self.shared.scale;
                let max = self.max_hscroll();
                self.pane_mut().hscroll.jump(by, max);
                self.changed();
            }
            Pointer::Axis { vertical, discrete, .. } => {
                let lines = self.wheel_lines(vertical, discrete);
                self.scroll(lines, position);
            }
        }
    }

    /// A mouse button pressed: on what the window draws over the session first, else to the
    /// session (as a click or a report the program asked for).
    fn press(&mut self, b: mouse::Button, position: (f64, f64)) {
        // One thing is held at a time: a button the program heard pressed hears it let go
        // before another press takes the grab.
        if let Some(Grab::Mouse(id, held)) = self.grab.take_if(|g| matches!(g, Grab::Mouse(..))) {
            self.report(id, held, mouse::Event::Release, position);
        }
        if self.menu.is_some() {
            let item = self.menu_item_at(position);
            self.menu_do(item);
            return;
        }
        if b == mouse::Button::Left && self.bar_press(position) {
            return;
        }
        if self.commands.is_some() {
            if b == mouse::Button::Left {
                self.palette_press(position);
            }
            return;
        }
        if self.pane().history.is_some() {
            if b == mouse::Button::Left {
                self.history_press(position);
            }
            return;
        }
        if b == mouse::Button::Left && self.badge_at(position).is_none() && (self.bar_grab(position) || self.along_grab(position)) {
            return;
        }
        if self.picker.is_none() && b == mouse::Button::Left && self.edge_press(position, 0) {
            return;
        }
        if let Some((row, col)) = self.side_cell(position) {
            match b {
                mouse::Button::Left => self.side_tap(row, col),
                mouse::Button::Right => drop(self.side_menu(position)),
                _ => {}
            }
            return;
        }
        // The first press while the list has the keys only gives them back.
        if self.side_focus && self.picker.is_none() {
            self.side_unfocus();
            return;
        }
        // A press on another pane only gives it the keys: the program there hears nothing of it.
        if let Some(id) = self.pane_at(position).filter(|id| *id != self.focus && self.picker.is_none()) {
            self.focus_pane(id);
            return;
        }
        if self.picker.is_none() && b == mouse::Button::Left && self.context_press(position) {
            return;
        }
        if self.picker.is_some() || self.badge_at(position).is_some() {
            if b == mouse::Button::Left {
                self.tap(position);
            }
            return;
        }
        // A link opens on Ctrl+click even where the program takes the mouse: a click with Ctrl on
        // anything else goes to it as before.
        if b == mouse::Button::Left
            && self.modifiers.ctrl
            && self.pane().screen.as_ref().is_some_and(|s| s.modes.mouse)
            && let Some(link) = self.link_at(position)
        {
            return self.open_link(&link);
        }
        if self.report(self.focus, b, mouse::Event::Press, position) {
            self.grab = Some(Grab::Mouse(self.focus, b));
            return;
        }
        match b {
            mouse::Button::Left if self.modifiers.ctrl => {
                if let Some(link) = self.link_at(position) {
                    self.open_link(&link);
                }
            }
            mouse::Button::Left => self.click(position),
            mouse::Button::Middle => self.paste_primary(),
            mouse::Button::Right => {
                let link = self.link_at(position);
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
