//! The mouse: what is under it, selecting, links, the menu, and clicks a program asked for.

use super::*;

impl View {
    /// A press on the context line: taken by it, the ended session cleared away by its button.
    fn context_press(&mut self, at: (f64, f64)) -> bool {
        let Some(line) = self.context_line() else { return false };
        if !self.inside(at, line[0].rect) {
            return false;
        }
        if self.context().is_some_and(|c| c.tone == Tone::Ended) && line.get(2).is_some_and(|b| self.inside(at, b.rect)) {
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
        if self.history.is_some() {
            return None;
        }
        if let Some((row, col)) = self.side_cell(at) {
            return self.list.side_hit_at(row, col, self.side_shown() as u16, self.full_grid().rows).map(Target::Side);
        }
        let picker = self.picker.as_ref()?;
        let l = self.layout();
        let row = (at.1 * self.scale - l.origin.1 as f64) / l.cell.1 as f64;
        let col = ((at.0 * self.scale - l.origin.0 as f64) / l.cell.0 as f64).max(0.0);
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
                self.out.push(Effect::Hold { id: TIP, hold: self.holds, after: TIP_AFTER });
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
        let dragging = self.selecting_with_pointer || self.mouse_held.is_some() || self.edge_drag || self.bar_drag.is_some() || self.along_drag.is_some();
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

    /// The menu at a surface point: the link there, the selection, and what is always there.
    pub(super) fn show_menu(&mut self, at: (f64, f64), link: Option<links::Link>) {
        let mut items: Vec<menu::Item> = link.map(menu::Item::OpenLink).into_iter().collect();
        if self.selection.zip(self.screen.as_ref()).is_some_and(|(sel, s)| !sel.text(s).is_empty()) {
            items.push(menu::Item::Copy);
        }
        items.extend([menu::Item::Paste, menu::Item::NewWindow]);
        self.menu_over(at, items);
    }

    /// The menu of the session at `at` in the sidebar, when there is one: renaming it, and
    /// ending it while it runs or taking it off the list once it ended.
    pub(super) fn side_menu(&mut self, at: (f64, f64)) -> bool {
        let Some((row, col)) = self.side_cell(at) else { return false };
        let (cols, rows) = (self.side_shown() as u16, self.full_grid().rows);
        let Some(s) = self.list.side_session_at(row, col, cols, rows) else { return false };
        let name = s.name.clone();
        let last = if s.ended.is_some() { menu::Item::RemoveSession(name.clone()) } else { menu::Item::EndSession(name.clone()) };
        self.menu_over(at, vec![menu::Item::RenameSession(name), last]);
        true
    }

    /// Whether a session of the sidebar is at `at`.
    pub(super) fn side_session(&self, at: (f64, f64)) -> bool {
        let (cols, rows) = (self.side_shown() as u16, self.full_grid().rows);
        self.side_cell(at).is_some_and(|(row, col)| self.list.side_session_at(row, col, cols, rows).is_some())
    }

    fn menu_over(&mut self, at: (f64, f64), items: Vec<menu::Item>) {
        let (bw, bh) = self.buffer_size();
        let s = self.scale as f32;
        let cell = (self.fonts.cell_width, self.fonts.cell_height);
        self.menu = Some(menu::Menu::at(items, (at.0 as f32 * s, at.1 as f32 * s), cell, (bw as f32, bh as f32), self.bar_height(), s));
        self.changed();
    }

    pub(super) fn menu_item_at(&self, at: (f64, f64)) -> Option<menu::Item> {
        let s = self.scale as f32;
        self.menu.as_ref()?.hit((at.0 as f32 * s, at.1 as f32 * s)).cloned()
    }

    /// An item of the menu done, or (none) the menu put away with the selection.
    pub(super) fn menu_do(&mut self, item: Option<menu::Item>) {
        self.menu = None;
        match item {
            Some(menu::Item::OpenLink(link)) => self.open_link(&link),
            Some(menu::Item::Copy) => self.copy_selection(),
            Some(menu::Item::Paste) => self.paste_clipboard(),
            Some(menu::Item::NewWindow) => self.send(Request::Cwd),
            Some(menu::Item::RenameSession(name)) => {
                self.side_focus();
                self.list.rename(&name);
            }
            Some(menu::Item::EndSession(name) | menu::Item::RemoveSession(name)) => self.choose(picker::Choice::Kill(name)),
            None => {}
        }
        self.selection = None;
        self.changed();
    }

    pub(super) fn select_from(&mut self, at: (f64, f64), unit: selection::Unit) {
        self.selection = self.cell_at(at).map(|cell| selection::Selection::new(cell, unit));
        self.changed();
    }

    pub(super) fn select_to(&mut self, at: (f64, f64)) {
        let Some(cell) = self.cell_at(at) else { return };
        if let Some(sel) = &mut self.selection
            && sel.head != cell
        {
            sel.head = cell;
            self.changed();
        }
    }

    /// A click on the screen: a selection by characters, words or lines as the clicks come.
    fn click(&mut self, at: (f64, f64)) {
        let Some(cell) = self.cell_at(at) else { return };
        let now = std::time::Instant::now();
        let count = match self.last_click {
            Some((t, was, n)) if was == cell && now.duration_since(t).as_millis() < 400 => n % 3 + 1,
            _ => 1,
        };
        self.last_click = Some((now, cell, count));
        let unit = [selection::Unit::Char, selection::Unit::Word, selection::Unit::Line][count as usize - 1];
        self.select_from(at, unit);
        self.selecting_with_pointer = true;
    }

    /// A selection made: it is the primary selection, for a middle click to paste.
    pub(super) fn selected(&mut self) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        let text = sel.text(screen);
        self.set_primary(text);
    }

    /// Tells the program of the mouse when it asked and Shift is not held; false otherwise.
    pub(super) fn report(&mut self, button: mouse::Button, event: mouse::Event, at: (f64, f64)) -> bool {
        let Some(screen) = self.screen.as_ref().filter(|s| s.modes.mouse && self.picker.is_none() && !self.modifiers.shift) else { return false };
        let Some(cell) = self.mouse_at(at) else { return false };
        let m = mouse::Mods { shift: false, alt: self.modifiers.alt, ctrl: self.modifiers.ctrl };
        match mouse::encode(button, event, cell, m, &screen.modes) {
            Some(bytes) => {
                self.send(Request::Input(bytes));
                true
            }
            None => event != mouse::Event::Press,
        }
    }

    pub(super) fn link_at(&self, at: (f64, f64)) -> Option<links::Link> {
        let screen = self.screen.as_ref()?;
        links::at(screen, self.cell_at(at)?, &self.ground(), &|path| path.exists())
    }

    /// Where a path written in the session's text is looked for: its folder and the top of
    /// that folder's git tree. Under ssh the folder is this machine's and the text another's.
    pub(super) fn ground(&self) -> links::Ground {
        let info = self.list.sessions.iter().find(|s| s.name == self.name);
        let away = info.and_then(|s| s.program.as_deref()).is_some_and(|p| matches!(p, "ssh" | "mosh" | "mosh-client"));
        let folder = info.and_then(|s| s.cwd.as_deref()).filter(|_| !away).map(std::path::PathBuf::from);
        let top = folder.as_deref().and_then(crate::status::tree).map(|tree| tree.root).filter(|root| Some(root) != folder.as_ref());
        links::Ground { home: std::env::home_dir(), bases: folder.into_iter().chain(top).collect() }
    }

    /// The link under the pointer is underlined: looked for when the pointer comes to another
    /// cell, not while it selects or a program has the mouse.
    fn follow_link(&mut self, at: (f64, f64)) {
        let asked = self.screen.as_ref().is_some_and(|s| s.modes.mouse) && !self.modifiers.ctrl;
        let cell = self.cell_at(at).filter(|_| self.picker.is_none() && self.browse.is_none() && !self.selecting_with_pointer && !asked);
        if cell == self.link_cell {
            return;
        }
        let on = |link: &links::Link| cell.is_some_and(|c| link.cells.contains(&c));
        let link = match self.link_under.take() {
            Some(link) if on(&link) => Some(link),
            _ => cell.and_then(|_| self.link_at(at)),
        };
        self.set_link_under(link, cell);
    }

    pub(super) fn set_link_under(&mut self, link: Option<links::Link>, cell: Option<(usize, usize)>) {
        self.link_cell = cell;
        if link != self.link_under {
            self.link_under = link;
            self.changed();
        }
    }

    pub(super) fn open_link(&mut self, link: &links::Link) {
        self.open_at(&link.target, link.place);
    }

    /// In what the settings name for it, else the desktop's.
    pub(super) fn open(&mut self, link: &str) {
        self.open_at(link, None);
    }

    fn open_at(&mut self, link: &str, place: Option<links::Place>) {
        match opener::chosen(link, place, &self.config.open_url, &self.config.open_file) {
            Some((setting, words)) => opener::run(setting, &words),
            None => self.out.push(Effect::Open(link.to_owned())),
        }
    }

    /// The selection's text onto the clipboard.
    pub(super) fn copy_selection(&mut self) {
        let (Some(sel), Some(screen)) = (&self.selection, &self.screen) else { return };
        let text = sel.text(screen);
        self.set_clipboard(text);
    }

    pub(super) fn set_clipboard(&mut self, text: String) {
        if !text.is_empty() {
            self.out.push(Effect::Clipboard(text));
        }
    }

    /// The selection's text as the primary selection.
    fn set_primary(&mut self, text: String) {
        if !text.is_empty() {
            self.out.push(Effect::Primary(text));
        }
    }

    /// A click or a tap at a surface point: on the picker, a choice.
    pub(super) fn tap(&mut self, (x, y): (f64, f64)) {
        if self.on_badge((x, y)) {
            return self.go_to_bottom();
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
        let row = ((y * self.scale - l.origin.1 as f64) / l.cell.1 as f64).floor();
        let col = ((x * self.scale - l.origin.0 as f64) / l.cell.0 as f64).floor().max(0.0) as usize;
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
            Pointer::Motion if self.edge_drag => self.edge_drag_to(position),
            Pointer::Motion if self.bar_drag.is_some() => self.bar_drag_to(position.1),
            Pointer::Motion if self.along_drag.is_some() => self.along_drag_to(position.0),
            Pointer::Motion => {
                let held = self.mouse_held.unwrap_or(mouse::Button::None);
                let cell = self.mouse_at(position);
                if cell != self.mouse_cell && self.report(held, mouse::Event::Motion, position) {
                    self.mouse_cell = cell;
                } else if self.selecting_with_pointer {
                    self.select_to(position);
                }
                self.follow_link(position);
            }
            Pointer::Release(_) if self.edge_drag => self.edge_done(),
            Pointer::Release(_) if self.bar_drag.take().is_some() || self.along_drag.take().is_some() => {
                self.changed();
            }
            Pointer::Release(b) => {
                let Some(b) = b else { return };
                if self.mouse_held == Some(b) {
                    self.mouse_held = None;
                    self.report(b, mouse::Event::Release, position);
                    return;
                }
                if b == mouse::Button::Left && std::mem::take(&mut self.selecting_with_pointer) {
                    if self.selection.is_some_and(|s| s.unit == selection::Unit::Char && s.anchor == s.head) {
                        self.selection = None;
                        self.changed();
                    } else {
                        self.selected();
                    }
                }
            }
            Pointer::Axis { vertical, discrete, .. } if self.side_cell(position).is_some() => {
                let lines = self.wheel_lines(vertical, discrete);
                self.list.scroll_side(lines);
                self.changed();
            }
            Pointer::Axis { horizontal, vertical, .. } if self.max_hscroll() > 0.0 && (horizontal != 0.0 || self.modifiers.shift) => {
                // Sideways, or Shift and the wheel, along the long lines.
                let by = if horizontal != 0.0 { horizontal } else { vertical } * self.scale;
                self.hscroll.jump(by, self.max_hscroll());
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
        if self.history.is_some() {
            if b == mouse::Button::Left {
                self.history_press(position);
            }
            return;
        }
        if b == mouse::Button::Left && !self.on_badge(position) && (self.bar_grab(position) || self.along_grab(position)) {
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
        if self.picker.is_none() && b == mouse::Button::Left && self.context_press(position) {
            return;
        }
        if self.picker.is_some() || self.on_badge(position) {
            if b == mouse::Button::Left {
                self.tap(position);
            }
            return;
        }
        // A link opens on Ctrl+click even where the program takes the mouse: a click with Ctrl on
        // anything else goes to it as before.
        if b == mouse::Button::Left
            && self.modifiers.ctrl
            && self.screen.as_ref().is_some_and(|s| s.modes.mouse)
            && let Some(link) = self.link_at(position)
        {
            return self.open_link(&link);
        }
        if self.report(b, mouse::Event::Press, position) {
            self.mouse_held = Some(b);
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
        if discrete != 0 { discrete as f64 * 3.0 } else { vertical / (self.fonts.cell_height as f64 / self.scale) }
    }
}
