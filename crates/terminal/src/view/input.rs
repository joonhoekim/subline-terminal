//! Keys, typed text and pastes: to the screen up, else to the session.

use super::*;

impl View {
    pub fn key(&mut self, event: &Key) {
        self.key_kind(event, keys::Kind::Press);
    }

    fn key_kind(&mut self, event: &Key, kind: keys::Kind) {
        if self.menu.take().is_some() {
            self.changed();
        }
        if self.pending_paste.is_some() && event.keysym.is_modifier_key() {
            return;
        }
        if let Some(text) = self.pending_paste.take() {
            if matches!(event.keysym, Keysym::Return | Keysym::KP_Enter) {
                self.paste_now(text);
            }
            return self.changed();
        }
        if self.hints.is_some() && event.keysym.is_modifier_key() {
            return;
        }
        if let Some(mut hints) = self.hints.take() {
            let text = event.utf8.as_deref().filter(|t| !self.modifiers.ctrl && !self.modifiers.alt && t.chars().all(char::is_alphabetic) && !t.is_empty());
            match text.map(|t| hints.typed(t)) {
                Some(crate::hints::Typed::More) => self.hints = Some(hints),
                Some(crate::hints::Typed::Picked(links::Spot::Link(link), false)) => self.open_link(&link),
                Some(crate::hints::Typed::Picked(links::Spot::Link(link), true)) => self.set_clipboard(link.target),
                Some(crate::hints::Typed::Picked(links::Spot::Hash(hash, _), _)) => self.set_clipboard(hash),
                Some(crate::hints::Typed::Nothing) | None => {}
            }
            return self.changed();
        }
        let action = self.action(event.keysym);
        if self.select.is_some() {
            return match action {
                Some(action @ (bindings::Action::SelectMode | bindings::Action::FontBigger | bindings::Action::FontSmaller | bindings::Action::FontReset)) => {
                    self.perform(action);
                }
                _ => self.select_key(event),
            };
        }
        if self.picker.is_some() {
            return self.picker_key(event, action);
        }
        if self.commands.is_some() {
            return self.palette_key(event, action);
        }
        if self.history.is_some() {
            return self.history_key(event, action);
        }
        if self.side_focus && self.side_shown() > 0 {
            return self.side_key(event, action);
        }
        // An ended session takes no keys: Enter clears it away.
        if self.ended.is_some() && action.is_none() {
            if matches!(event.keysym, Keysym::Return | Keysym::KP_Enter) {
                self.dismiss();
            }
            return;
        }
        if self.find.is_some() && action != Some(bindings::Action::Find) {
            if let Some(action) = action
                && self.perform(action)
            {
                return;
            }
            return self.find_key(event);
        }
        if let Some(action) = action
            && self.perform(action)
        {
            return;
        }
        self.key_as(event, kind);
    }

    /// The terminal's own key `sym` is with the modifiers held, unless the settings await a key
    /// to write down.
    fn action(&self, sym: Keysym) -> Option<bindings::Action> {
        if self.picker.as_ref().is_some_and(picker::Picker::recording) {
            return None;
        }
        self.config.keys.action(sym, &self.modifiers)
    }

    /// Whether `sym` with `m` held is one of the terminal's own keys here, or the settings await
    /// it: the window keeps the others for the system.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn takes_key(&self, sym: Keysym, m: &Modifiers) -> bool {
        self.picker.as_ref().is_some_and(picker::Picker::recording) || self.config.keys.action(sym, m).is_some()
    }

    /// A key on the overlay: the terminal's keys that make sense over it, the overlay's own
    /// otherwise.
    fn picker_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        let m = self.modifiers;
        match action {
            Some(Action::OpenConfig) => {}
            // The sessions: the settings go and the list beside the session has the keys.
            Some(Action::Sessions | Action::PickSession) => {
                if let Some(picker) = &mut self.picker {
                    picker.show(picker::Tab::Sessions);
                }
            }
            Some(action @ (Action::NewWindow | Action::CloseWindow | Action::Paste | Action::FontBigger | Action::FontSmaller | Action::FontReset)) => {
                self.perform(action);
            }
            _ => {
                if let Some(choice) = self.picker.as_mut().and_then(|p| p.key(event, &m)) {
                    self.choose(choice);
                }
            }
        }
        self.page_left();
        self.preview_kept();
        self.changed();
    }

    /// Does what a key of the terminal's own asks; false leaves the key to the program.
    pub(super) fn perform(&mut self, action: bindings::Action) -> bool {
        use bindings::Action;
        let alt_screen = self.screen.as_ref().is_some_and(|s| s.modes.alt_screen);
        match action {
            Action::Copy => self.copy_selection(),
            Action::Paste => self.paste_clipboard(),
            Action::FontBigger => self.set_font_size(self.font_size + FONT_STEP),
            Action::FontSmaller => self.set_font_size(self.font_size - FONT_STEP),
            Action::FontReset => self.set_font_size(self.config.size),
            // In the session's folder, once the daemon tells it.
            Action::NewWindow => self.send(Request::Cwd),
            Action::Palette => self.open_palette(),
            Action::History => self.open_history(),
            Action::Find => {
                self.find = match self.find.take() {
                    Some(_) => None,
                    None => Some(find::Find::default()),
                };
                self.changed();
            }
            Action::PreviousCommand | Action::NextCommand => {
                self.pending_jump = Some(action == Action::PreviousCommand);
                self.send(Request::Prompts);
            }
            Action::ToggleWrap => self.set_unwrap(!self.unwrap),
            Action::CopyOutput | Action::OpenOutput => {
                self.output_to = if action == Action::OpenOutput { OutputTo::File } else { OutputTo::Clipboard };
                let below = self.offset;
                self.send(Request::CommandOutput { below });
            }
            Action::SelectMode => self.toggle_select(),
            Action::Hints => {
                let Some(screen) = self.screen.as_ref().filter(|_| self.browse.is_none()) else { return true };
                let known = std::cell::RefCell::new(std::collections::HashMap::new());
                let exists = |path: &std::path::Path| *known.borrow_mut().entry(path.to_owned()).or_insert_with(|| path.exists());
                let hints = crate::hints::Hints::of(links::spots(screen, &self.ground(), &exists));
                self.hints = (!hints.hints.is_empty()).then_some(hints);
                self.changed();
            }
            Action::OpenScrollback => {
                if let Some(screen) = &self.screen {
                    self.scrollback_asked = true;
                    let rows = (screen.history + screen.rows as usize).min(u16::MAX as usize) as u16;
                    self.send(Request::Peek { name: self.name.clone(), offset: 0, rows });
                }
            }
            Action::PickSession | Action::Sessions => self.side_focus(),
            Action::Sidebar => self.toggle_expanded(),
            Action::NextSession => self.step_session(1),
            Action::NextWaiting => {
                if let Some(name) = self.list.waiting_after(&self.name) {
                    self.choose(picker::Choice::Attach(name));
                }
            }
            Action::LastSession => {
                if let Some(name) = self.last.clone().filter(|n| *n != self.name && self.list.running().contains(n)) {
                    self.choose(picker::Choice::Attach(name));
                }
            }
            Action::PreviousSession => self.step_session(-1),
            Action::GoTo(n) => {
                if let Some(name) = self.list.running().get(n as usize - 1).cloned() {
                    self.choose(picker::Choice::Attach(name));
                }
            }
            Action::NewSession => self.choose(picker::Choice::New(None)),
            Action::CloseWindow => self.close(),
            Action::RenameSession => {
                let name = self.name.clone();
                self.side_focus();
                self.list.rename(&name);
                self.changed();
            }
            Action::EndSession if self.ended.is_some() => self.dismiss(),
            // The list asks, as when its own key is pressed on the session: the second ends it.
            Action::EndSession => {
                let name = self.name.clone();
                self.side_focus();
                self.list.ask_end(&name);
                self.changed();
            }
            Action::ScrollPageUp | Action::ScrollPageDown | Action::ScrollTop | Action::ScrollBottom if alt_screen => return false,
            Action::ScrollPageUp | Action::ScrollPageDown => {
                let page = self.screen.as_ref().map_or(1.0, |s| (s.rows - s.above).max(2) as f64 - 1.0);
                self.scroll(if action == Action::ScrollPageUp { -page } else { page }, self.pointer_at);
            }
            Action::ScrollTop => {
                self.scroller.jump(self.max_scroll(), self.max_scroll());
                self.follow_scroll();
                self.changed();
            }
            Action::ScrollBottom => self.go_to_bottom(),
            Action::LineStart
            | Action::LineEnd
            | Action::WordBack
            | Action::WordForward
            | Action::DeleteToLineStart
            | Action::DeleteToLineEnd
            | Action::DeleteWordForward
                if self.find.is_some() =>
            {
                return false;
            }
            Action::LineStart => self.send_key(Keysym::Home, None, Modifiers::default()),
            Action::LineEnd => self.send_key(Keysym::End, None, Modifiers::default()),
            Action::WordBack => self.send_key(Keysym::b, Some("b"), Modifiers { alt: true, ..Modifiers::default() }),
            Action::WordForward => self.send_key(Keysym::f, Some("f"), Modifiers { alt: true, ..Modifiers::default() }),
            Action::DeleteToLineStart => self.send_key(Keysym::u, Some("\x15"), Modifiers { ctrl: true, ..Modifiers::default() }),
            Action::DeleteToLineEnd => self.send_key(Keysym::k, Some("\x0b"), Modifiers { ctrl: true, ..Modifiers::default() }),
            Action::DeleteWordForward => self.send_key(Keysym::d, Some("d"), Modifiers { alt: true, ..Modifiers::default() }),
            Action::ClearHistory => {
                self.send(Request::ClearHistory);
                self.selection = None;
                self.go_to_bottom();
            }
            Action::SelectAll => {
                if let Some(s) = &self.screen {
                    let mut all = selection::Selection::new((s.above as usize, 0), selection::Unit::Line);
                    all.head = (s.rows as usize - 1, s.cols as usize - 1);
                    self.selection = Some(all);
                    self.selected();
                    self.changed();
                }
            }
            Action::OpenConfig => self.open_settings(),
        }
        true
    }

    /// `sym` sent to the program as if pressed with `m`, whatever is held.
    fn send_key(&mut self, sym: Keysym, text: Option<&str>, m: Modifiers) {
        let modes = self.screen.as_ref().map(|s| s.modes).unwrap_or_default();
        if let Some(bytes) = keys::encode_event(sym, text, &m, &modes, keys::Kind::Press) {
            self.typed(bytes);
        }
    }

    pub(super) fn key_as(&mut self, event: &Key, kind: keys::Kind) {
        let modes = self.screen.as_ref().map(|s| s.modes).unwrap_or_default();
        let Some(bytes) = keys::encode_event(event.keysym, event.utf8.as_deref(), &self.modifiers, &modes, kind) else {
            return;
        };
        if kind == keys::Kind::Release {
            self.send(Request::Input(bytes));
        } else {
            self.typed(bytes);
        }
    }

    /// A key held down, repeating: the terminal's own keys and the overlays' repeat as pressed,
    /// and only the program hears it as a repeat.
    pub fn key_repeat(&mut self, event: &Key) {
        let kind = if self.action(event.keysym).is_some() { keys::Kind::Press } else { keys::Kind::Repeat };
        self.key_kind(event, kind);
    }

    /// Focus came or went: the program hears it when it asked to.
    pub fn focus(&mut self, on: bool) {
        self.focused = on;
        self.blink_on = true;
        if !self.name.is_empty() {
            self.send(Request::Focus(on));
        }
        if self.picker.is_none() && self.screen.as_ref().is_some_and(|s| s.modes.focus_events) {
            self.send(Request::Input(if on { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() }));
        }
        self.changed();
    }

    /// What was typed goes to the session, and the window back to the live screen.
    pub fn typed(&mut self, bytes: Vec<u8>) {
        self.selection = None;
        self.blink_on = true;
        self.follow_cursor = self.unwrap;
        if let Some(picker) = &mut self.picker {
            if let Some(choice) = picker.typed(&String::from_utf8_lossy(&bytes)) {
                self.choose(choice);
            }
            self.preview_kept();
            return self.changed();
        }
        if let Some(commands) = &mut self.commands {
            commands.typed(&String::from_utf8_lossy(&bytes));
            return self.changed();
        }
        if self.side_focus && self.side_shown() > 0 {
            if let Some(choice) = self.list.typed(&String::from_utf8_lossy(&bytes)) {
                self.side_choose(choice);
            }
            self.follow_browse();
            return self.changed();
        }
        if let Some(find) = &mut self.find {
            find.query.push_str(&String::from_utf8_lossy(&bytes));
            let query = find.query.clone();
            return self.send(Request::Find { query });
        }
        if self.offset != 0 || self.scroller.px != 0.0 {
            self.scroller.reset();
            self.follow_scroll();
        }
        self.send(Request::Input(bytes));
    }

    pub(super) fn paste_clipboard(&mut self) {
        self.pasting_primary = false;
        self.out.push(Effect::Paste(Selection::Clipboard));
    }

    pub(super) fn paste_primary(&mut self) {
        self.pasting_primary = true;
        self.out.push(Effect::Paste(Selection::Primary));
    }

    fn pastes_to_session(&self) -> bool {
        self.picker.is_none() && self.find.is_none() && self.commands.is_none() && !(self.side_focus && self.side_shown() > 0)
    }

    /// Pasted text as the program expects it: lines end in CR, and inside brackets when it
    /// asked for them. Control characters but the tab and the line's end are dropped: an
    /// escape would end the brackets early or be a key the text never meant. Text of many
    /// lines going to the session waits to be asked about as the settings say
    /// (`paste.confirm`); a middle click's does not.
    pub fn paste(&mut self, text: String) {
        let text: String = text.replace("\r\n", "\r").replace('\n', "\r").chars().filter(|c| !c.is_control() || matches!(c, '\t' | '\r')).collect();
        let to_session = self.pastes_to_session();
        let bracketed = to_session && self.screen.as_ref().is_some_and(|s| s.modes.bracketed_paste);
        let asks = match self.config.paste_confirm.as_str() {
            "never" => false,
            "multiline" => true,
            _ => !bracketed,
        };
        if to_session && asks && !self.pasting_primary && text.contains('\r') {
            self.pending_paste = Some(text);
            return self.changed();
        }
        self.paste_now(text);
    }

    pub(super) fn paste_now(&mut self, text: String) {
        let bracketed = self.pastes_to_session() && self.screen.as_ref().is_some_and(|s| s.modes.bracketed_paste);
        let bytes = if bracketed { format!("\x1b[200~{text}\x1b[201~") } else { text };
        self.typed(bytes.into_bytes());
    }
}
