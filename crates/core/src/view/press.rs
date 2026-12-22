//! What takes a press: the pointer's press and a finger's tap find it in one order.

use super::*;

/// What a press at a surface point goes to: the first of these that is there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum PressTo {
    /// What ssh asks is up: a press answers nothing and puts nothing away.
    Asked,
    /// The menu up: an item of it, or beside it to put it away.
    Menu,
    /// The topbar: its buttons, or moving the window.
    TopBar,
    /// The palette up: a row, its line, or elsewhere to put it away.
    Palette,
    /// The focused pane's command history up: a row, its line, or elsewhere to put it away.
    History,
    /// The thumb of a pane's scrollbar or of its bar along the bottom.
    ScrollBar,
    /// The list's right edge, to drag.
    Edge,
    /// A location in the sidebar.
    Side(SidePoint),
    /// Anywhere else while the list has the keys: they are given back, and that is all.
    GiveBackKeys,
    /// A border between panes.
    Border,
    /// A pane's header.
    Header,
    /// A context line.
    ContextLine,
    /// The badge of a pane's output not seen.
    Badge(PaneId),
    /// A pane without the keys or a channel on the meter. Its program hears nothing.
    OtherPane(PaneId),
    /// The page over the window.
    Page,
    /// Beside the panes, where those folded leave the room empty.
    Nothing,
    /// The focused pane: its program, or the terminal's selection.
    Program,
}

impl View {
    /// What a press at a surface point goes to now, by the pointer or a finger; `left` is false
    /// for a button of the pointer's other than the left, which the topbar, the thumbs, the
    /// edge, the borders and the context lines do not take.
    pub(super) fn press_to(&self, at: (f64, f64), by: By, left: bool) -> PressTo {
        let page = self.page.is_some();
        if self.asked() && !(left && self.on_topbar(at)) {
            PressTo::Asked
        } else if self.pointer.menu.is_some() {
            PressTo::Menu
        } else if left && self.on_topbar(at) {
            PressTo::TopBar
        } else if self.palette.is_some() {
            PressTo::Palette
        } else if self.pane().command_history.is_some() {
            PressTo::History
        } else if left && !page && self.badge_at(at).is_none() && self.thumb_at(at).is_some() {
            PressTo::ScrollBar
        } else if left && !page && self.edge_at(at, by.of(0, 1)) {
            PressTo::Edge
        } else if let Some(point) = self.side_point(at) {
            PressTo::Side(point)
        } else if !page && self.sidebar.focused {
            PressTo::GiveBackKeys
        } else if left && let Some(id) = self.channel_at(at) {
            PressTo::OtherPane(id)
        } else if left && self.border_at(at, by).is_some() {
            PressTo::Border
        } else if self.header_at(at).is_some() {
            PressTo::Header
        } else if left && !page && self.on_context_line(at) {
            PressTo::ContextLine
        } else if let Some(id) = self.badge_at(at) {
            PressTo::Badge(id)
        } else if let Some(id) = self.pane_at(at).filter(|id| *id != self.panes.focus && !page) {
            PressTo::OtherPane(id)
        } else if page {
            PressTo::Page
        } else if self.off_panes(at) {
            PressTo::Nothing
        } else {
            PressTo::Program
        }
    }

    /// A mouse button pressed: on what the window draws over the session first, else to the
    /// session (as a click or a report the program asked for).
    pub(super) fn press(&mut self, b: mouse::Button, position: (f64, f64)) {
        // One thing is held at a time: a button the program heard pressed hears it let go
        // before another press takes the grab.
        if let Some(Grab::Mouse(id, held)) = self.pointer.grab.take_if(|g| matches!(g, Grab::Mouse(..))) {
            self.report(id, held, mouse::Event::Release, position);
        }
        self.end_layout_grab();
        if self.attachment_press(b, position) {
            return;
        }
        let left = b == mouse::Button::Left;
        match self.press_to(position, By::Pointer, left) {
            PressTo::Menu => {
                let item = self.menu_item_at(position);
                self.menu_do(item);
            }
            PressTo::TopBar => self.bar_press(position),
            PressTo::Palette if left => self.palette_press(position),
            PressTo::History if left => self.history_press(position),
            PressTo::ScrollBar => self.thumb_take(position),
            PressTo::Edge => self.pointer.grab = Some(Grab::Edge),
            PressTo::Side(point) => {
                // On macOS Ctrl and the left button are the right one.
                let b = if cfg!(target_os = "macos") && left && self.modifiers.ctrl { mouse::Button::Right } else { b };
                match b {
                    // A running session is held: let go, it is shown; dragged, it moves.
                    mouse::Button::Left => match self.side_running_at(position).filter(|_| self.side_press() == picker::Press::Plain) {
                        Some(name) => self.pointer.grab = Some(Grab::Session { name, from: position, by: By::Pointer }),
                        None => self.side_tap(point),
                    },
                    mouse::Button::Right => drop(self.side_menu(position)),
                    _ => {}
                }
            }
            PressTo::GiveBackKeys => self.side_unfocus(),
            PressTo::Border => self.border_press(position, By::Pointer),
            PressTo::Header => self.header_press(position, left),
            PressTo::ContextLine => self.context_press(position),
            PressTo::Badge(id) if left => self.badge_tap(id),
            PressTo::OtherPane(id) => self.focus_pane(id),
            PressTo::Page if left => {
                let bar = self.color_bar_at(position);
                self.page_tap(position);
                self.pointer.grab = bar.map(Grab::ColorBar);
            }
            PressTo::Program
                if left
                    && !self.modifiers.shift
                    && !self.modifiers.ctrl
                    && !self.modifiers.alt
                    && !self.modifiers.logo
                    && (self.open_picture_at(position) || self.open_web_at(position)) => {}
            PressTo::Program => self.program_press(b, position),
            PressTo::Asked | PressTo::Palette | PressTo::History | PressTo::Badge(_) | PressTo::Page | PressTo::Nothing => {}
        }
    }

    /// Only an explicit web button takes a plain click from a mouse-reporting
    /// application. Inspect a single cell without scanning the row for paths.
    fn open_web_at(&mut self, position: (f64, f64)) -> bool {
        let Some((row, col)) = self.cell_at(self.panes.focus, position) else { return false };
        let Some(screen) = self.pane().screen.as_ref() else { return false };
        let Some(link) = screen
            .cells
            .get(row * screen.cols as usize + col)
            .and_then(|cell| cell.link)
            .and_then(|i| screen.links.get(i as usize))
            .filter(|link| proto::web_key(link).is_some())
        else {
            return false;
        };
        let link = link.clone();
        self.shared.open(&link);
        true
    }

    /// A press on the focused pane: a link opened with Ctrl, a report the program asked for, a
    /// selection begun, the primary selection pasted, or the menu.
    fn program_press(&mut self, b: mouse::Button, position: (f64, f64)) {
        let left = b == mouse::Button::Left;
        // A link opens on Ctrl+click even where the program takes the mouse: a click with Ctrl on
        // anything else goes to it as before.
        let ctrl = self.modifiers.ctrl && self.shared.config.link_click != config::LinkClick::Menu;
        if left
            && ctrl
            && self.pane().screen.as_ref().is_some_and(|s| s.modes.mouse)
            && let Some(link) = self.link_clicked(self.panes.focus, position)
        {
            return self.open_link(&link);
        }
        if self.report(self.panes.focus, b, mouse::Event::Press, position) {
            self.pointer.grab = Some(Grab::Mouse(self.panes.focus, b));
            return;
        }
        match b {
            mouse::Button::Left if ctrl => {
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

    /// A finger went down at a surface point and takes at once what it takes as it goes down:
    /// the menu's item (done when it lifts), the topbar, the palette and the history, and a
    /// thumb, the list's edge, a border or a colour bar of the settings to drag. False when what
    /// it went down on waits for it to lift or hold.
    pub(super) fn finger_press(&mut self, id: i32, position: (f64, f64)) -> bool {
        let to = self.press_to(position, By::Finger, true);
        match to {
            PressTo::Menu => self.pointer.menu_press = Some(self.menu_item_at(position)),
            PressTo::TopBar => self.bar_press(position),
            PressTo::Palette => self.palette_press(position),
            PressTo::History => self.history_press(position),
            PressTo::ScrollBar => self.thumb_take(position),
            PressTo::Edge => self.pointer.grab = Some(Grab::Edge),
            PressTo::Border => self.border_press(position, By::Finger),
            PressTo::Page if let Some(bar) = self.color_bar_at(position) => {
                self.page_tap(position);
                self.pointer.grab = Some(Grab::ColorBar(bar));
            }
            _ => return false,
        }
        if matches!(to, PressTo::ScrollBar | PressTo::Edge | PressTo::Border | PressTo::Page) {
            let pane = self.pane_under(position);
            self.touch.finger = Some(touch::Finger::new(id, pane, position, true, None));
        }
        true
    }

    /// A finger lifted where it went down, without moving or holding: what it went down on takes
    /// the tap. Two taps soon after each other on a magnified pane put it back to its size.
    pub(super) fn finger_tap(&mut self, at: (f64, f64), on: PaneId) {
        if self.attachment_press(mouse::Button::Left, at) {
            return;
        }
        let to = self.press_to(at, By::Finger, true);
        if to == PressTo::Program && (self.open_picture_at(at) || self.open_web_at(at)) {
            return;
        }
        if matches!(to, PressTo::OtherPane(_) | PressTo::Program) && self.channel_at(at).is_none() {
            let now = std::time::Instant::now();
            let magnified = self.panes.all[&on].magnified != 1.0;
            if magnified && self.touch.last_tap.is_some_and(|t| now.duration_since(t).as_millis() < 350) {
                self.unmagnify(on);
                self.touch.last_tap = None;
                return;
            }
            self.touch.last_tap = Some(now);
        }
        match to {
            PressTo::Side(point) => self.side_tap(point),
            PressTo::GiveBackKeys => self.side_unfocus(),
            PressTo::Header => self.header_tap(at),
            PressTo::ContextLine => self.context_press(at),
            PressTo::Badge(id) => self.badge_tap(id),
            PressTo::OtherPane(id) => self.focus_pane(id),
            PressTo::Page => self.page_tap(at),
            PressTo::Program => {
                if self.pane_mut().selection.take().is_some() {
                    self.changed();
                }
                if self.report(self.panes.focus, mouse::Button::Left, mouse::Event::Press, at) {
                    self.report(self.panes.focus, mouse::Button::Left, mouse::Event::Release, at);
                }
            }
            // Taken as the finger went down; what came up since takes nothing.
            PressTo::Asked
            | PressTo::Menu
            | PressTo::TopBar
            | PressTo::Palette
            | PressTo::History
            | PressTo::ScrollBar
            | PressTo::Edge
            | PressTo::Border
            | PressTo::Nothing => {}
        }
    }

    /// A press on a pane's badge: the pane takes the keys, at its live screen.
    fn badge_tap(&mut self, id: PaneId) {
        self.focus_pane(id);
        self.go_to_bottom(id);
    }

    /// The bar of the colour being chosen in the settings at a surface point.
    fn color_bar_at(&self, at: (f64, f64)) -> Option<usize> {
        match self.target_at(at) {
            Some(Target::Picker(picker::Hit::Settings(crate::settings::Hit::Bar(bar, ..)))) => Some(bar),
            _ => None,
        }
    }

    /// A press on the page over the window: a choice.
    fn page_tap(&mut self, (x, y): (f64, f64)) {
        let l = self.cell_grid();
        let row = ((y * self.shared.scale - l.origin.1 as f64) / l.cell.1 as f64).floor();
        let col = ((x * self.shared.scale - l.origin.0 as f64) / l.cell.0 as f64).floor().max(0.0) as usize;
        let (grid, shift) = (self.page_grid(), self.modifiers.shift);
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
}
