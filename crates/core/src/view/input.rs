//! Keys, typed text and pastes: to the screen up, else to the session.

use super::*;

/// What takes a key: the first of these that is up, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeysTo {
    /// What ssh asks, before anything else.
    Ask,
    /// Opening something of the other machine asked about: Enter opens it, another key lets it
    /// go.
    FarAsk,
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
    /// Waiting for the next session after an exit.
    Ended,
    /// Finding in the focused pane, after the terminal's own keys.
    Find,
    /// The focused pane's session, after the terminal's own keys.
    Session,
}

impl View {
    /// A key pressed, with the modifiers held as it was.
    pub fn key(&mut self, event: &Key, modifiers: Modifiers) {
        self.used();
        self.modifiers = modifiers;
        self.key_kind(event, keys::Kind::Press);
    }

    /// A key let go, with the modifiers held as it was: the program hears of it when it asked
    /// (the kitty protocol), unless a page or sizing the panes has the keys, or it ended that.
    pub fn key_release(&mut self, event: &Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        if event.keysym == Keysym::Escape && std::mem::take(&mut self.viewer_escape) {
            return;
        }
        if self.viewer.is_some() {
            return;
        }
        if self.resize.ended_by.take_if(|k| *k == event.keysym).is_some() {
            return;
        }
        if !matches!(self.keys_to(), KeysTo::Ask | KeysTo::Page | KeysTo::Resize) {
            self.key_as(event, keys::Kind::Release);
        }
    }

    /// What a key goes to now.
    pub(super) fn keys_to(&self) -> KeysTo {
        if self.asked() {
            return KeysTo::Ask;
        }
        if self.far_asks_keys() {
            return KeysTo::FarAsk;
        }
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
        self.sidebar.focused && (self.side_shown() > 0 || self.panel_area().is_some())
    }

    fn key_kind(&mut self, event: &Key, kind: keys::Kind) {
        use bindings::Action;
        if self.viewer.is_some() {
            return self.viewer_key(event.keysym);
        }
        if matches!(event.keysym, Keysym::Return | Keysym::KP_Enter | Keysym::Escape) && !self.attachments.images.is_empty() {
            self.attachments = Default::default();
            self.changed();
        }
        self.resize.ended_by = None;
        if self.pointer.menu.take().is_some() {
            self.changed();
        }
        if matches!(self.pointer.grab, Some(Grab::Dock { .. } | Grab::Reorder { .. })) && event.keysym == Keysym::Escape {
            return self.end_layout_grab();
        }
        let to = self.keys_to();
        if matches!(to, KeysTo::PendingPaste | KeysTo::Hints | KeysTo::FarAsk) && event.keysym.is_modifier_key() {
            return;
        }
        let action = self.action(event.keysym);
        match to {
            KeysTo::Ask => self.asked_key(event, action),
            KeysTo::PendingPaste => self.paste_answered(event),
            KeysTo::FarAsk => self.far_answered(matches!(event.keysym, Keysym::Return | Keysym::KP_Enter)),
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
            KeysTo::Ended if action.is_none() && !self.away() => {}
            KeysTo::Ended | KeysTo::Find | KeysTo::Session => {
                if !event.keysym.is_modifier_key() {
                    self.far_typed_past();
                }
                let to = if to == KeysTo::Ended { self.keys_past_ended() } else { to };
                if let Some(action) = action
                    && self.perform(action)
                {
                    return;
                }
                let enter = matches!(event.keysym, Keysym::Return | Keysym::KP_Enter)
                    && kind == keys::Kind::Press
                    && matches!(self.modifiers, Modifiers { shift: false, alt: false, ctrl: false, logo: false, .. });
                if to == KeysTo::Find && action != Some(Action::Find) {
                    self.find_key(event);
                } else if event.keysym == Keysym::Escape && self.pane().upload.is_some() {
                    self.cancel_upload(self.panes.focus);
                } else if event.keysym == Keysym::Escape && self.fetches() {
                    self.stop_fetching();
                } else if self.away() && enter {
                    self.attach_again(true);
                } else {
                    self.key_as(event, kind);
                }
            }
        }
    }

    /// A key while a paste is asked about: Enter pastes it, another lets it go; neither is
    /// typed.
    fn paste_answered(&mut self, event: &Key) {
        if let Some((text, _)) = self.pane_mut().pending_paste.take()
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

    /// Whether the terminal handles this action. The workbench manages its own sessions and
    /// panes. Elsewhere a single pane needs direction keys only for the session list.
    pub(super) fn takes(&self, action: bindings::Action) -> bool {
        use bindings::Action;
        if action == Action::ToggleWrap && self.slc_pane(self.panes.focus) {
            return self.keys_to() == KeysTo::Session;
        }
        if self.slc_mode() {
            return matches!(
                action,
                Action::Copy
                    | Action::Paste
                    | Action::SelectAll
                    | Action::CopyContext
                    | Action::ResetTerminal
                    | Action::SelectMode
                    | Action::Hints
                    | Action::Find
                    | Action::FontBigger
                    | Action::FontSmaller
                    | Action::FontReset
                    | Action::NewWindow
                    | Action::CloseWindow
                    | Action::OpenConfig
                    | Action::Help
                    | Action::LineStart
                    | Action::LineEnd
                    | Action::WordBack
                    | Action::WordForward
                    | Action::DeleteToLineStart
                    | Action::DeleteToLineEnd
                    | Action::DeleteWordForward
            );
        }
        let in_list = self.list_has_keys();
        let beside = match action {
            Action::FocusLeft => self.docked_width() > 0.0 || in_list,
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
                if let Some(page) = &mut self.page {
                    page.show(picker::Tab::Sessions);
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
        if let Some(page) = self.page.as_mut().filter(|p| p.tab != tab) {
            page.show(tab);
        }
    }

    /// What the terminal does asked for without its key, from a menu.
    pub fn act(&mut self, action: bindings::Action) {
        use bindings::Action;
        if self.viewer.is_some() {
            return match action {
                Action::FontBigger => self.viewer_key(Keysym::plus),
                Action::FontSmaller => self.viewer_key(Keysym::minus),
                Action::FontReset => self.viewer_key(Keysym::_0),
                _ => (),
            };
        }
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

    pub(super) fn key_as(&mut self, event: &Key, kind: keys::Kind) {
        let modes = self.pane().screen.as_ref().map(|s| s.modes).unwrap_or_default();
        // Keep kitty's full event encoding here. In slc the inner program decides.
        if matches!(event.keysym, Keysym::Return | Keysym::KP_Enter)
            && matches!(self.modifiers, Modifiers { shift: true, alt: false, ctrl: false, logo: false, .. })
            && kind != keys::Kind::Release
            && modes.kitty == 0
            && self.shared.config.shift_enter_newline
            && let Some(text) = self.shift_enter(&modes)
        {
            self.typed(text.as_bytes().to_vec());
            return;
        }
        let Some(bytes) = keys::encode_event(event.keysym, event.utf8.as_deref(), &self.modifiers, &modes, kind) else {
            return;
        };
        if kind == keys::Kind::Release {
            self.pane_mut().send(Request::Input(bytes));
        } else {
            self.typed(bytes);
        }
    }

    fn shift_enter(&self, modes: &proto::Modes) -> Option<&'static str> {
        if self.slc_pane(self.panes.focus) {
            return Some(proto::SHIFT_ENTER);
        }
        let program = self.shown_info().and_then(|info| info.program.as_deref());
        proto::shift_enter(modes, program)
    }

    /// A key held down, repeating: the terminal's own keys and the overlays' repeat as pressed,
    /// and only the program hears it as a repeat.
    pub fn key_repeat(&mut self, event: &Key, modifiers: Modifiers) {
        self.used();
        if self.viewer_escape && event.keysym == Keysym::Escape {
            return;
        }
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
        self.used();
        self.tell_presence();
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
    pub(super) fn typed_to(&mut self, id: PaneId, bytes: Vec<u8>) {
        self.blink_on = true;
        if self.asked() {
            self.asked_text(&String::from_utf8_lossy(&bytes));
            return self.changed();
        }
        self.far_typed_past();
        if let Some(pane) = self.panes.all.get_mut(&id) {
            pane.selection = None;
        }
        if let Some(page) = &mut self.page {
            if let Some(choice) = page.typed(&String::from_utf8_lossy(&bytes)) {
                self.choose(choice);
            }
            self.preview_kept();
            return self.changed();
        }
        if let Some(commands) = &mut self.palette {
            commands.typed(&String::from_utf8_lossy(&bytes));
            self.list_folders();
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
        if self.away() && self.panes.all[&id].command_history.is_none() {
            return self.untyped();
        }
        self.fate_read();
        if self.panes.all[&id].upload.as_ref().is_some_and(|u| !u.has_room(bytes.len())) {
            return self.failed(lang::t().upload_full.to_owned());
        }
        let place = self.place_of(id);
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        if pane.command_history.is_some() {
            return;
        }
        if let Some(find) = &mut pane.find {
            find.query.push_str(&String::from_utf8_lossy(&bytes));
            let ask = find.ask();
            return pane.send(ask);
        }
        pane.back_to_live(&self.shared, &place);
        pane.follow_cursor = match bytes.iter().any(|b| matches!(b, b'\r' | b'\n')) {
            _ if !pane.unwrap => Follow::No,
            true => Follow::ToNextLine,
            false => Follow::Line,
        };
        pane.unheard |= pane.upload.is_none();
        pane.send(Request::Input(bytes));
    }

    pub(super) fn paste_clipboard(&mut self) {
        self.paste_to = Some((self.panes.focus, PasteSource::Clipboard));
        self.paste_secret = self.asked_secret();
        self.shared.out.push(Effect::Paste(PasteSource::Clipboard));
    }

    pub(super) fn paste_primary(&mut self) {
        self.paste_secret = self.asked_secret();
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

    pub(super) fn pastes_to_session(&self, id: PaneId) -> bool {
        let taken = self.panes.all.get(&id).is_some_and(|p| p.find.is_some() || p.command_history.is_some());
        self.page.is_none() && !taken && !self.asked() && self.palette.is_none() && !self.list_has_keys()
    }

    /// Pasted text as the program expects it ([`keys::pasted`]), and inside brackets when it
    /// asked for them. Text of many lines going to the session waits to be asked about as the
    /// settings say (`paste.confirm`); a middle click's does not. It goes to the pane it was
    /// asked for in. Characters that show nothing are taken out of it, and the window says so.
    pub fn paste(&mut self, text: String) {
        if self.viewer.is_some() {
            self.paste_to = None;
            return;
        }
        let (id, from) = self.paste_to.take().unwrap_or((self.panes.focus, PasteSource::Clipboard));
        // Another program may give it late: ssh does not ask for it any more, and it may be a password.
        if std::mem::take(&mut self.paste_secret) && !self.asked_secret() {
            return;
        }
        let text = keys::pasted(&text);
        let (text, hidden) = if self.shared.config.strip_hidden { hidden::stripped(&text) } else { (text, 0) };
        let to_session = self.pastes_to_session(id);
        let Some(pane) = self.panes.all.get_mut(&id) else { return };
        let bracketed = to_session && pane.bracketed();
        let asks = match self.shared.config.paste_confirm {
            config::PasteConfirm::Never => false,
            config::PasteConfirm::Multiline => true,
            config::PasteConfirm::Unbracketed => !bracketed,
        };
        if to_session && asks && from != PasteSource::Primary && text.contains('\r') {
            pane.pending_paste = Some((text, hidden));
            return self.changed();
        }
        if hidden > 0 {
            self.tell((lang::t().hidden_removed)(hidden), Tone::Look, TOLD_FOR);
        }
        self.paste_now(id, text);
    }

    pub(super) fn paste_now(&mut self, id: PaneId, text: String) {
        let bracketed = self.pastes_to_session(id) && self.panes.all.get(&id).is_some_and(Pane::bracketed);
        self.typed_to(id, if bracketed { keys::bracketed(&text) } else { text.into_bytes() });
    }
}
