//! A terminal hosted inside another window, and what the host can restore by session alone.

use super::*;

impl View {
    /// Leaves the window controls to the host and starts with the sidebar collapsed. Call after
    /// construction, before the first size or scale that fits and attaches the session.
    pub fn embed(&mut self) {
        self.embedded = true;
        self.shared.notifies = false;
        self.sidebar.expanded = false;
    }

    fn embedded_info(&self) -> Option<&proto::SessionInfo> {
        let pane = self.pane();
        if self.exit || self.conns.reconnecting.is_some() || pane.awaited != 0 || pane.ended.is_some() || pane.gone || pane.name.is_empty() {
            return None;
        }
        self.shown_info()
    }

    /// The focused pane's live attachment, once the pane and the session list agree on its name.
    pub fn embedded_session(&self) -> Option<(proto::SessionId, String)> {
        self.embedded_info().map(|s| (s.id, s.name.clone()))
    }

    /// Whether replacing this view with a new attachment would interrupt input, reading or a
    /// layout of the user's own. This describes the view, not the activity of the program in it.
    pub fn embedded_busy(&self) -> bool {
        let pane = self.pane();
        let layout = self.panes.all.len() != 1 || !self.views.is_empty() || self.following.is_some() || self.sidebar.expanded;
        let input = self.keys_to() != KeysTo::Session || self.sidebar.focused || self.paste_to.is_some() || !self.ime.preedit.is_empty();
        let gesture = self.pointer.grab.is_some()
            || self.pointer.menu.is_some()
            || self.pointer.pressed.is_some()
            || self.touch.finger.is_some()
            || self.touch.pinch.is_some();
        let pending = self.reaching.is_some()
            || self.sending.under_way()
            || !pane.cwd_for.is_empty()
            || pane.text_for.is_some()
            || pane.select_cut.is_some()
            || pane.pending_jump != 0;
        let reading = pane.selection.is_some()
            || pane.screen.as_ref().is_none_or(|s| s.offset != 0)
            || pane.history.offset() != 0
            || pane.history.motion.px != 0.0
            || pane.history.motion.is_dragging()
            || pane.hscroll.px != 0.0
            || pane.magnified != 1.0
            || pane.moving();
        layout || input || gesture || pending || reading || self.embedded_info().is_none()
    }
}

impl View {
    /// The image at an unmodified press on a visible picture cell, not on a control
    /// above it. The host receives bounded RGBA pixels, never a file name to open.
    pub fn embedded_picture(&self, at: (f64, f64)) -> Option<(u32, u32, Vec<u8>)> {
        if !self.embedded || self.pointer.grab.is_some() || self.press_to(at, By::Pointer, true) != press::PressTo::Program {
            return None;
        }
        let pane = self.pane();
        let screen = pane.screen.as_ref()?;
        if screen.images.is_empty() {
            return None;
        }
        let (row, col) = self.cell_at(self.panes.focus, at)?;
        let index = row * usize::from(screen.cols) + col;
        let (_, place) = crate::picture::places(screen).into_iter().find(|(i, _)| *i == index)?;
        let (p, cols, rows) = pane.pictures.get(place.id)?;
        if place.col >= cols || place.row >= rows {
            return None;
        }
        let (rgba, w, h) = crate::picture::fitted(&p.rgba, p.width, p.height, 1024).unwrap_or_else(|| ((*p.rgba).clone(), p.width, p.height));
        Some((w, h, rgba))
    }
}
