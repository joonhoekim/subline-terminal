//! Keys, typed text and pastes: to the screen up, else to the session.

use super::*;

/// What takes a key: the first of these that is up, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeysTo {
    /// The focused pane's paste asked about: Enter pastes it, another key lets it go.
    PendingPaste,
    /// The focused pane's hints.
    Hints,
    /// Selecting with the keys in the focused pane, but for the keys that end it and size the
    /// font.
    Select,
    /// The page over the window.
    Page,
    Palette,
    /// The focused pane's command history.
    History,
    /// The session list, while it has the keys and shows.
    Sidebar,
    /// Sizing and placing the panes.
    Resize,
    /// The focused pane's session ended: Enter clears it away, and only the terminal's own
    /// keys go on to what is below.
    Ended,
    /// Finding in the focused pane, after the terminal's own keys.
    Find,
    /// The focused pane's session, after the terminal's own keys.
    Session,
}

impl View {
    /// A key pressed, with the modifiers held as it was.
    pub fn key(&mut self, event: &Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.key_kind(event, keys::Kind::Press);
    }

    /// A key let go, with the modifiers held as it was: the program hears of it when it asked
    /// (the kitty protocol), unless a page or sizing the panes has the keys, or it ended that.
    pub fn key_release(&mut self, event: &Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        if self.resize.ended_by.take_if(|k| *k == event.keysym).is_some() {
            return;
        }
        if !matches!(self.keys_to(), KeysTo::Page | KeysTo::Resize) {
            self.key_as(event, keys::Kind::Release);
        }
    }

    /// What a key goes to now.
    pub(super) fn keys_to(&self) -> KeysTo {
        let pane = self.pane();
        if pane.pending_paste.is_some() {
            KeysTo::PendingPaste
        } else if pane.hints.is_some() {
            KeysTo::Hints
        } else if pane.select.is_some() {
            KeysTo::Select
        } else if self.page.is_some() {
            KeysTo::Page
        } else if self.palette.is_some() {
            KeysTo::Palette
        } else if pane.command_history.is_some() {
            KeysTo::History
        } else if self.list_has_keys() {
            KeysTo::Sidebar
        } else if self.resize.on {
            KeysTo::Resize
        } else if pane.ended.is_some() {
            KeysTo::Ended
        } else {
            self.keys_past_ended()
        }
    }

    /// What a key goes to when the focused pane's session having ended does not take it:
    /// finding, else the session.
    fn keys_past_ended(&self) -> KeysTo {
        if self.pane().find.is_some() { KeysTo::Find } else { KeysTo::Session }
    }

    /// Whether the session list has the keys and shows.
    pub(super) fn list_has_keys(&self) -> bool {
        self.sidebar.focused && self.side_shown() > 0
    }

    fn key_kind(&mut self, event: &Key, kind: keys::Kind) {
        use bindings::Action;
        self.resize.ended_by = None;
        if self.pointer.menu.take().is_some() {
            self.changed();
        }
        if matches!(self.pointer.grab, Some(Grab::Dock { .. } | Grab::Reorder)) && event.keysym == Keysym::Escape {
            return self.end_layout_grab();
        }
        let to = self.keys_to();
        if matches!(to, KeysTo::PendingPaste | KeysTo::Hints) && event.keysym.is_modifier_key() {
            return;
        }
        let action = self.action(event.keysym);
        match to {
            KeysTo::PendingPaste => self.paste_answered(event),
            KeysTo::Hints => self.hints_key(event),
            KeysTo::Select => match action {
                Some(action @ (Action::SelectMode | Action::FontBigger | Action::FontSmaller | Action::FontReset)) => {
                    self.perform(action);
                }
                _ => self.select_key(event),
            },
            KeysTo::Page => self.picker_key(event, action),
            KeysTo::Palette => self.palette_key(event, action),
            KeysTo::History => self.history_key(event, action),
            KeysTo::Sidebar => self.side_key(event, action),
            KeysTo::Resize => self.resize_key(event),
            KeysTo::Ended if action.is_none() => {
                if matches!(event.keysym, Keysym::Return | Keysym::KP_Enter) {
                    self.dismiss();
                }
            }
            KeysTo::Ended | KeysTo::Find | KeysTo::Session => {
                let to = if to == KeysTo::Ended { self.keys_past_ended() } else { to };
                if let Some(action) = action
                    && self.perform(action)
                {
                    return;
                }
                if to == KeysTo::Find && action != Some(Action::Find) { self.find_key(event) } else { self.key_as(event, kind) }
            }
        }
    }

    /// A key while a paste is asked about: Enter pastes it, another lets it go; neither is
    /// typed.
    fn paste_answered(&mut self, event: &Key) {
        if let Some(text) = self.pane_mut().pending_paste.take()
            && matches!(event.keysym, Keysym::Return | Keysym::KP_Enter)
        {
            self.paste_now(self.panes.focus, text);
        }
        self.changed();
    }

    /// A key while the hints are up: a letter narrows them or picks one, another key stops
    /// them; none is typed. What is picked is opened, or copied (a link picked in capitals, a
    /// hash).
    fn hints_key(&mut self, event: &Key) {
        let Some(mut hints) = self.pane_mut().hints.take() else { return };
        let text = event.utf8.as_deref().filter(|t| !self.modifiers.ctrl && !self.modifiers.alt && t.chars().all(char::is_alphabetic) && !t.is_empty());
        match text.map(|t| hints.typed(t)) {
            Some(crate::hints::Typed::More) => self.pane_mut().hints = Some(hints),
            Some(crate::hints::Typed::Picked(links::Spot::Link(link), false)) => self.open_link(&link),
            Some(crate::hints::Typed::Picked(links::Spot::Link(link), true)) => self.shared.set_clipboard(link.target),
            Some(crate::hints::Typed::Picked(links::Spot::Hash(hash, _), _)) => self.shared.set_clipboard(hash),
            Some(crate::hints::Typed::Nothing) | None => {}
        }
        self.changed();
    }

    /// The terminal's own key `sym` is with the modifiers held, unless the settings await a key
    /// to write down.
    fn action(&self, sym: Keysym) -> Option<bindings::Action> {
        if self.page.as_ref().is_some_and(picker::Picker::recording) {
            return None;
        }
        self.shared.config.keys.action(sym, &self.modifiers)
    }

    /// Whether `sym` with `m` held is one of the terminal's own keys here, or the settings await
    /// it: the window keeps the others for the system.
    pub fn takes_key(&self, sym: Keysym, m: &Modifiers) -> bool {
        self.page.as_ref().is_some_and(picker::Picker::recording) || self.shared.config.keys.action(sym, m).is_some_and(|a| self.takes(a))
    }

    /// Whether the terminal does `action` here: the keys between panes only in a split window,
    /// and while the sessions are shown beside the panes, the one that goes left to them, and
    /// in them those that go up, down and back right.
    fn takes(&self, action: bindings::Action) -> bool {
        use bindings::Action;
        let in_list = self.list_has_keys();
        let beside = match action {
            Action::FocusLeft => self.side_cols() > 0 || in_list,
            Action::FocusRight | Action::FocusUp | Action::FocusDown => in_list,
            _ => false,
        };
        !action.of_panes() || self.panes.all.len() > 1 || beside
    }

    /// A key on the overlay: the terminal's keys that make sense over it, the overlay's own
    /// otherwise.
    fn picker_key(&mut self, event: &Key, action: Option<bindings::Action>) {
        use bindings::Action;
        let m = self.modifiers;
        match action {
            Some(action @ (Action::OpenConfig | Action::Help)) => self.turn_page(action),
            // The sessions: the settings go and the list beside the session has the keys.
            Some(Action::Sessions) => {
                if let Some(picker) = &mut self.page {
                    picker.show(picker::Tab::Sessions);
                }
            }
            Some(
                action @ (Action::NewWindow
                | Action::CloseWindow
                | Action::ClosePane
                | Action::Paste
                | Action::FontBigger
                | Action::FontSmaller
                | Action::FontReset),
            ) => {
                self.perform(action);
            }
            _ => {
                if let Some(choice) = self.page.as_mut().and_then(|p| p.key(event, &m)) {
                    self.choose(choice);
                }
            }
        }
        self.page_left();
        self.preview_kept();
        self.changed();
    }

    /// The page `action` asks for (the settings or the help) in the place of the one that is up.
    fn turn_page(&mut self, action: bindings::Action) {
        let tab = if action == bindings::Action::Help { picker::Tab::Help } else { picker::Tab::Settings };
        if let Some(picker) = self.page.as_mut().filter(|p| p.tab != tab) {
            picker.show(tab);
        }
    }

    /// What the terminal does asked for without its key, from a menu.
    pub fn act(&mut self, action: bindings::Action) {
        use bindings::Action;
        if self.page.is_some() && matches!(action, Action::OpenConfig | Action::Help) {
            self.turn_page(action);
        } else {
            self.perform(action);
        }
        self.changed();
    }

    /// The keys as the settings have them.
    pub fn keymap(&self) -> &bindings::Keymap {
        &self.shared.config.keys
    }

    /// Does what a key of the terminal's own asks; false leaves the key to the program.
    pub(super) fn perform(&mut self, action: bindings::Action) -> bool {
        use bindings::Action;
        let alt_screen = self.pane().screen.as_ref().is_some_and(|s| s.modes.alt_screen);
        match action {
            _ if !self.takes(action) => return false,
            Action::Copy => {
                let (pane, shared) = self.parts();
                pane.copy_selection(shared);
            }
            Action::Paste => self.paste_clipboard(),
            Action::FontBigger => self.set_font_size(self.font_size + FONT_STEP),
            Action::FontSmaller => self.set_font_size(self.font_size - FONT_STEP),
            Action::FontReset => self.set_font_size(self.shared.config.size),
            // In the session's folder, once the daemon tells it.
            Action::NewWindow => self.pane_mut().ask_cwd(CwdFor::NewWindow),
            Action::Split => self.split(Placement::Mode),
            Action::SplitRight => self.split(Placement::Side(panes::Side::Right)),
            Action::SplitDown => self.split(Placement::Side(panes::Side::Bottom)),
            Action::FocusLeft => self.focus_toward(panes::Side::Left),
            Action::FocusRight => self.focus_toward(panes::Side::Right),
            Action::FocusUp => self.focus_toward(panes::Side::Top),
            Action::FocusDown => self.focus_toward(panes::Side::Bottom),
            Action::MoveSessionUp => self.move_session(-1),
            Action::MoveSessionDown => self.move_session(1),
            Action::NextPane => self.focus_pane(self.panes.tree.next(self.panes.focus)),
            Action::PreviousPane => self.focus_pane(self.panes.tree.previous(self.panes.focus)),
            Action::PromotePane => self.rearrange(|tree, focus, _, _| tree.promote(focus)),
            Action::MovePaneLeft => self.move_pane(panes::Side::Left),
            Action::MovePaneRight => self.move_pane(panes::Side::Right),
            Action::MovePaneUp => self.move_pane(panes::Side::Top),
            Action::MovePaneDown => self.move_pane(panes::Side::Bottom),
            Action::ResizePanes => self.start_resizing(),
            Action::EqualizePanes => self.rearrange(|tree, _, room, master| tree.equalize(room, master)),
            Action::RetilePanes => self.rearrange(|tree, _, room, master| tree.retile(room, master)),
            Action::ZoomPane => self.toggle_zoom(),
            Action::ClosePane => self.close_focused(),
            Action::PaneToWindow => self.pane_to_window(),
            Action::Palette => self.open_palette(),
            Action::History => self.open_history(),
            Action::Find => {
                let pane = self.pane_mut();
                pane.find = match pane.find.take() {
                    Some(_) => None,
                    None => Some(find::Find::default()),
                };
                self.changed();
            }
            Action::PreviousCommand | Action::NextCommand => {
                let pane = self.pane_mut();
                pane.pending_jump = Some(action == Action::PreviousCommand);
                pane.send(Request::Prompts);
            }
            Action::ToggleWrap => {
                let unwrap = !self.pane().unwrap;
                self.set_unwrap(unwrap);
            }
            Action::CopyOutput | Action::OpenOutput => {
                let pane = self.pane_mut();
                pane.output_to = if action == Action::OpenOutput { OutputTo::File } else { OutputTo::Clipboard };
                let below = pane.offset;
                pane.send(Request::CommandOutput { below });
            }
            Action::SelectMode => self.toggle_select(),
            Action::Hints => {
                let ground = self.ground(self.panes.focus);
                let browsing = self.sidebar.browse.is_some();
                let pane = self.pane_mut();
                let Some(screen) = pane.screen.as_ref().filter(|_| !browsing) else { return true };
                let known = std::cell::RefCell::new(std::collections::HashMap::new());
                let exists = |path: &std::path::Path| *known.borrow_mut().entry(path.to_owned()).or_insert_with(|| path.exists());
                let hints = crate::hints::Hints::of(links::spots(screen, &ground, &exists));
                pane.hints = (!hints.hints.is_empty()).then_some(hints);
                self.changed();
            }
            Action::OpenScrollback => {
                let pane = self.pane_mut();
                if let Some(screen) = &pane.screen {
                    let rows = (screen.history + screen.rows as usize).min(u16::MAX as usize) as u16;
                    pane.scrollback_asked = true;
                    let name = pane.name.clone();
                    pane.send(Request::Peek { name, offset: 0, rows });
                }
            }
            Action::Sessions => self.side_focus(),
            Action::Sidebar => self.toggle_expanded(),
            Action::NextSession => self.step_session(1),
            Action::NextWaiting => {
                if let Some(name) = self.sidebar.list.waiting_after(&self.pane().name) {
                    self.choose(picker::Choice::Attach(name));
                }
            }
            Action::LastSession => {
                let pane = self.pane();
                if let Some(name) = pane.last.clone().filter(|n| *n != pane.name && self.sidebar.list.running().contains(n) && !self.shown_beside(n)) {
                    self.choose(picker::Choice::Attach(name));
                }
            }
            Action::PreviousSession => self.step_session(-1),
            Action::GoTo(n) => {
                if let Some(name) = self.sidebar.list.running().get(n as usize - 1).cloned() {
                    self.choose(picker::Choice::Attach(name));
                }
            }
            Action::NewSession => self.choose(picker::Choice::New(None)),
            Action::CloseWindow => self.close(),
            Action::RenameSession => {
                let name = self.pane().name.clone();
                self.side_focus();
                self.sidebar.list.rename(&name);
                self.changed();
            }
            Action::EndSession if self.pane().ended.is_some() => self.dismiss(),
            // The list asks, as when its own key is pressed on the session: the second ends it.
            Action::EndSession => {
                let name = self.pane().name.clone();
                self.side_focus();
                self.sidebar.list.ask_end(&name);
                self.changed();
            }
            Action::ScrollPageUp | Action::ScrollPageDown | Action::ScrollTop | Action::ScrollBottom if alt_screen => return false,
            Action::ScrollPageUp | Action::ScrollPageDown => {
                let page = self.pane().screen.as_ref().map_or(1.0, |s| (s.rows - s.above).max(2) as f64 - 1.0);
                self.scroll(self.panes.focus, if action == Action::ScrollPageUp { -page } else { page }, self.pointer.at);
            }
            Action::ScrollTop => {
                let place = self.place();
                let (pane, shared) = self.parts();
                let max = pane.max_scroll(shared);
                pane.scroller.jump(max, max);
                pane.follow_scroll(shared, &place);
                self.changed();
            }
            Action::ScrollBottom => self.go_to_bottom(self.panes.focus),
            Action::LineStart
            | Action::LineEnd
            | Action::WordBack
            | Action::WordForward
            | Action::DeleteToLineStart
            | Action::DeleteToLineEnd
            | Action::DeleteWordForward
                if self.pane().find.is_some() =>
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
                let pane = self.pane_mut();
                pane.send(Request::ClearHistory);
                pane.selection = None;
                self.go_to_bottom(self.panes.focus);
            }
            Action::SelectAll => {
                let (pane, shared) = self.parts();
                if let Some(s) = &pane.screen {
                    let mut all = selection::Selection::new((s.above as usize, 0), selection::Unit::Line);
                    all.head = (s.rows as usize - 1, s.cols as usize - 1);
                    pane.selection = Some(all);
                    pane.selected(shared);
                    shared.changed();
                }
            }
            Action::OpenConfig => self.open_settings(),
            Action::Help => self.open_help(),
        }
        true
    }

    /// `sym` sent to the program as if pressed with `m`, whatever is held.
    fn send_key(&mut self, sym: Keysym, text: Option<&str>, m: Modifiers) {
        let modes = self.pane().screen.as_ref().map(|s| s.modes).unwrap_or_default();
        if let Some(bytes) = keys::encode_event(sym, text, &m, &modes, keys::Kind::Press) {
            self.typed(bytes);
        }
    }

    pub(super) fn key_as(&mut self, event: &Key, kind: keys::Kind) {
        let modes = self.pane().screen.as_ref().map(|s| s.modes).unwrap_or_default();
        let Some(bytes) = keys::encode_event(event.keysym, event.utf8.as_deref(), &self.modifiers, &modes, kind) else {
            return;
        };
        if kind == keys::Kind::Release {
            self.pane_mut().send(Request::Input(bytes));
        } else {
            self.typed(bytes);
        }
    }

    /// A key held down, repeating: the terminal's own keys and the overlays' repeat as pressed,
    /// and only the program hears it as a repeat.
    pub fn key_repeat(&mut self, event: &Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        let kind = if self.action(event.keysym).is_some() { keys::Kind::Press } else { keys::Kind::Repeat };
        self.key_kind(event, kind);
    }

    /// Focus came or went: the daemon tells the program when it asked to.
    pub fn focus(&mut self, on: bool) {
        if !on {
            self.end_layout_grab();
            self.keys_away();
        }
        self.focused = on;
        self.blink_on = true;
        self.pane_mut().tell_focus(on);
        self.changed();
    }

    /// What was typed goes to the focused pane's session, and it back to the live screen.
    pub(crate) fn typed(&mut self, bytes: Vec<u8>) {
        self.typed_to(self.panes.focus, bytes);
    }

    /// What was typed goes to what has the keys: an overlay, else pane `id`'s session. The
    /// command history takes the keys and no text.
    fn typed_to(&mut self, id: PaneId, bytes: Vec<u8>) {
        self.blink_on = true;
        if let Some(pane) = self.panes.all.get_mut(&id) {
            pane.selection = None;
            pane.follow_cursor = pane.unwrap;
        }
        if let Some(picker) = &mut self.page {
            if let Some(choice) = picker.typed(&String::from_utf8_lossy(&bytes)) {
                self.choose(choice);
            }
            self.preview_kept();
            return self.changed();
        }
        if let Some(commands) = &mut self.palette {
            commands.typed(&String::from_utf8_lossy(&bytes));
            return self.changed();
        }
        if self.list_has_keys() {
            if let Some(choice) = self.sidebar.list.typed(&String::from_utf8_lossy(&bytes)) {
                self.side_choose(choice);
            }
            self.follow_browse();
            return self.changed();
        }
        if !self.panes.all.contains_key(&id) {
            return;
        }
        let place = self.place_of(id);
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        if pane.command_history.is_some() {
            return;
        }
        if let Some(find) = &mut pane.find {
            find.query.push_str(&String::from_utf8_lossy(&bytes));
            let query = find.query.clone();
            return pane.send(Request::Find { query });
        }
        pane.back_to_live(&self.shared, &place);
        pane.send(Request::Input(bytes));
    }

    pub(super) fn paste_clipboard(&mut self) {
        self.paste_to = Some((self.panes.focus, PasteSource::Clipboard));
        self.shared.out.push(Effect::Paste(PasteSource::Clipboard));
    }

    pub(super) fn paste_primary(&mut self) {
        let kept = match &self.shared.primary {
            Primary::System => None,
            Primary::Kept(kept) => Some(kept.0.borrow().clone()),
        };
        match kept {
            None => {
                self.paste_to = Some((self.panes.focus, PasteSource::Primary));
                self.shared.out.push(Effect::Paste(PasteSource::Primary));
            }
            Some(Some(text)) => {
                self.paste_to = Some((self.panes.focus, PasteSource::Primary));
                self.paste(text);
            }
            Some(None) => {}
        }
    }

    fn pastes_to_session(&self, id: PaneId) -> bool {
        let taken = self.panes.all.get(&id).is_some_and(|p| p.find.is_some() || p.command_history.is_some());
        self.page.is_none() && !taken && self.palette.is_none() && !self.list_has_keys()
    }

    /// Pasted text as the program expects it: lines end in CR, and inside brackets when it
    /// asked for them. Control characters but the tab and the line's end are dropped: an
    /// escape would end the brackets early or be a key the text never meant. Text of many
    /// lines going to the session waits to be asked about as the settings say
    /// (`paste.confirm`); a middle click's does not. It goes to the pane it was asked for in.
    pub fn paste(&mut self, text: String) {
        let (id, from) = self.paste_to.take().unwrap_or((self.panes.focus, PasteSource::Clipboard));
        let text: String = text.replace("\r\n", "\r").replace('\n', "\r").chars().filter(|c| !c.is_control() || matches!(c, '\t' | '\r')).collect();
        let to_session = self.pastes_to_session(id);
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        let bracketed = to_session && pane.bracketed();
        let asks = match self.shared.config.paste_confirm {
            config::PasteConfirm::Never => false,
            config::PasteConfirm::Multiline => true,
            config::PasteConfirm::Unbracketed => !bracketed,
        };
        if to_session && asks && from != PasteSource::Primary && text.contains('\r') {
            pane.pending_paste = Some(text);
            return self.changed();
        }
        self.paste_now(id, text);
    }

    pub(super) fn paste_now(&mut self, id: PaneId, text: String) {
        let bracketed = self.pastes_to_session(id) && self.panes.all.get(&id).is_some_and(Pane::bracketed);
        let bytes = if bracketed { format!("\x1b[200~{text}\x1b[201~") } else { text };
        self.typed_to(id, bytes.into_bytes());
    }
}
