//! The terminal's own keys (`bindings::Action`): what each does, whether a key, the palette, a
//! menu or the topbar asked for it.

use super::*;

/// How many rows `copy-context` takes: what a command and its answer fill, and no whole history.
const CONTEXT_ROWS: u16 = 200;

impl View {
    /// Does what a key of the terminal's own asks; false leaves the key to the program.
    pub(super) fn perform(&mut self, action: bindings::Action) -> bool {
        use bindings::Action;
        use panes::Side;
        if !self.takes(action) {
            return false;
        }
        if self.away() && action.of_daemon() {
            self.untyped();
            return true;
        }
        let alt_screen = self.pane().screen.as_ref().is_some_and(|s| s.modes.alt_screen);
        match action {
            Action::Copy => self.copy(),
            Action::CopyWithoutIndent => {
                let (pane, shared) = self.parts();
                pane.copy_without_indent(shared);
            }
            Action::SendSelection => self.send_selection(),
            Action::Paste => self.paste_clipboard(),
            Action::SelectAll => self.select_all(),
            Action::SelectMode => self.toggle_select(),
            Action::Hints => self.show_hints(),
            Action::Find => self.toggle_find(),
            // The workbench wraps its own text. CSI u distinguishes Ctrl+Shift+G from Ctrl+G.
            Action::ToggleWrap if self.slc_pane(self.panes.focus) => self.typed(b"\x1b[103;6u".to_vec()),
            Action::ToggleWrap => self.set_unwrap(!self.pane().unwrap),

            Action::FontBigger => self.set_font_size(self.font_size + FONT_STEP),
            Action::FontSmaller => self.set_font_size(self.font_size - FONT_STEP),
            Action::FontReset => self.set_font_size(self.shared.config.size),

            // In the session's folder, once the daemon tells it.
            Action::NewWindow => self.pane_mut().ask_cwd(CwdFor::NewWindow),
            Action::CloseWindow => self.close(),
            Action::Palette => self.open_palette(),
            Action::Remote => self.open_remote(),
            Action::OpenConfig => self.open_settings(),
            Action::Help => self.open_help(),

            Action::Split => self.split(Placement::Mode),
            Action::SplitRight => self.split(Placement::Side(Side::Right)),
            Action::SplitDown => self.split(Placement::Side(Side::Bottom)),
            Action::SplitLeft => self.split(Placement::Side(Side::Left)),
            Action::SplitUp => self.split(Placement::Side(Side::Top)),
            Action::FocusLeft => self.focus_toward(Side::Left),
            Action::FocusRight => self.focus_toward(Side::Right),
            Action::FocusUp => self.focus_toward(Side::Top),
            Action::FocusDown => self.focus_toward(Side::Bottom),
            Action::NextPane => self.focus_pane(self.panes.tree.next(self.panes.focus)),
            Action::PreviousPane => self.focus_pane(self.panes.tree.previous(self.panes.focus)),
            Action::MovePaneLeft => self.move_pane(Side::Left),
            Action::MovePaneRight => self.move_pane(Side::Right),
            Action::MovePaneUp => self.move_pane(Side::Top),
            Action::MovePaneDown => self.move_pane(Side::Bottom),
            Action::PromotePane => self.rearrange(|tree, focus, _, _| tree.promote(focus)),
            Action::EqualizePanes => self.rearrange(|tree, _, room, master| tree.equalize(room, master)),
            Action::RetilePanes => self.retile(),
            Action::ArrangePanes => drop(self.arrange()),
            Action::TransposePanes => self.rearrange(|tree, _, room, _| tree.transpose(room)),
            Action::ResizePanes => self.start_resizing(),
            Action::ZoomPane => self.toggle_zoom(),
            Action::FoldPane => self.toggle_fold(),
            Action::FoldPanes => self.toggle_folds(),
            Action::ViewPanes => self.view_panes(),
            Action::ClosePane => self.close_focused(),
            Action::PaneToWindow => self.pane_to_window(),

            Action::Sessions => self.side_focus(),
            Action::Sidebar => self.toggle_expanded(),
            Action::NewSessionIn => self.open_folders(),
            Action::NewSession => self.choose(picker::Choice::New(None)),
            Action::NextSession => self.step_session(1),
            Action::PreviousSession => self.step_session(-1),
            Action::NextWaiting => self.go_to_session(self.sidebar.list.waiting_after(&self.pane().name)),
            Action::LastSession => self.go_to_session(self.last_session()),
            Action::GoTo(n) => self.go_to_session(self.sidebar.list.running_drawn().get(n as usize - 1).cloned()),
            Action::MoveSessionUp => self.move_session(-1),
            Action::MoveSessionDown => self.move_session(1),
            Action::RenameSession => self.rename_shown(),
            Action::EndSession => self.ask_to_end_shown(),

            Action::History => self.open_history(),
            Action::PreviousCommand => self.jump_to_command(true),
            Action::NextCommand => self.jump_to_command(false),
            Action::CopyOutput => self.ask_output(OutputTo::Clipboard),
            Action::OpenOutput => self.ask_output(OutputTo::File),
            Action::OpenScrollback => self.ask_scrollback(),
            Action::ClearHistory => self.clear_history(),
            Action::NewOutput => self.go_to_new_output(),
            Action::CopyContext => self.ask_text(TextFor::Clipboard, CONTEXT_ROWS),
            Action::ResetTerminal => {
                let name = self.pane().name.clone();
                self.conns.window.send(&Request::named(name, Act::Reset));
            }
            Action::MuteSession => self.toggle_mute(&self.pane().name.clone()),
            Action::CopySessionName => self.shared.set_clipboard(self.panes.focused().name.clone()),
            Action::CopySessionId => {
                if let Some(id) = self.shown_info().map(|s| s.id) {
                    self.shared.set_clipboard(format!("#{id}"));
                }
            }

            Action::ScrollPageUp | Action::ScrollPageDown | Action::ScrollTop | Action::ScrollBottom if alt_screen => return false,
            Action::ScrollPageUp => self.scroll_pages(-1.0),
            Action::ScrollPageDown => self.scroll_pages(1.0),
            Action::ScrollTop => self.scroll_to_top(),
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
}

/// What is on the focused pane's screen: copied, selected, hinted, found.
impl View {
    fn copy(&mut self) {
        let (pane, shared) = self.parts();
        pane.copy_selection(shared);
    }

    /// Every line of the screen selected.
    fn select_all(&mut self) {
        let (pane, shared) = self.parts();
        if let Some(s) = &pane.screen {
            let mut all = selection::Selection::new((s.above as usize, 0), selection::Unit::Line);
            all.head = (s.rows as usize - 1, s.cols as usize - 1);
            pane.selection = Some(all);
            pane.selected(shared);
            shared.changed();
        }
    }

    /// Hints over the links, paths and hashes on the session's own screen, when it has any.
    fn show_hints(&mut self) {
        let ground = self.ground(self.panes.focus);
        let browsing = self.sidebar.browse.is_some();
        let pane = self.pane_mut();
        let Some(screen) = pane.screen.as_ref().filter(|_| !browsing) else { return };
        let known = std::cell::RefCell::new(std::collections::HashMap::new());
        let exists = |path: &std::path::Path| *known.borrow_mut().entry(path.to_owned()).or_insert_with(|| path.exists());
        let hints = crate::hints::Hints::of(links::spots(screen, &ground, &exists));
        pane.hints = (!hints.hints.is_empty()).then_some(hints);
        self.changed();
    }

    /// Finding begins, or ends.
    fn toggle_find(&mut self) {
        let (pane, shared) = self.parts();
        pane.find = match pane.find.take() {
            Some(_) => None,
            None => Some(find::Find { by: shared.find_by, ..Default::default() }),
        };
        self.changed();
    }
}

/// The sessions: another shown here, the one shown renamed or ended.
impl View {
    /// Goes to session `name`, when there is one, as pressing it in the list does.
    fn go_to_session(&mut self, name: Option<String>) {
        if let Some(name) = name {
            self.choose(picker::Choice::Attach(name));
            self.sidebar.list.side_follow();
        }
    }

    /// The session that had the focus before the focused pane's, when it still runs.
    fn last_session(&self) -> Option<String> {
        self.seen.1.clone().filter(|n| *n != self.pane().name && self.sidebar.list.running().contains(n))
    }

    /// The list takes the keys to type the shown session's new name.
    fn rename_shown(&mut self) {
        let name = self.pane().name.clone();
        self.side_focus();
        self.sidebar.list.rename(&name);
        self.changed();
    }

    /// The list asks whether to end the session shown, as when its own key is pressed on it:
    /// the second ends it.
    fn ask_to_end_shown(&mut self) {
        let name = self.pane().name.clone();
        self.side_focus();
        self.sidebar.list.ask_end(&name);
        self.changed();
    }
}

/// The commands typed in the focused pane's session and what they wrote.
impl View {
    /// To the prompt before (`back`) or after the one in sight, once the daemon tells where
    /// they are.
    fn jump_to_command(&mut self, back: bool) {
        let pane = self.pane_mut();
        pane.pending_jump += if back { -1 } else { 1 };
        pane.send(Request::Prompts);
    }

    /// The output of the command in sight asked for, to go `to` the clipboard or a file.
    fn ask_output(&mut self, to: OutputTo) {
        let pane = self.pane_mut();
        pane.output_to = to;
        let below = pane.history.offset();
        pane.send(Request::CommandOutput { below });
    }

    /// The whole history and the screen asked for, to be opened as a file.
    fn ask_scrollback(&mut self) {
        if let Some(screen) = &self.pane().screen {
            let rows = (screen.history + screen.rows as usize).min(u16::MAX as usize) as u16;
            self.ask_text(TextFor::File, rows);
        }
    }

    /// The last `rows` of the history and the screen asked for, to go `to` the clipboard or a file.
    fn ask_text(&mut self, to: TextFor, rows: u16) {
        let pane = self.pane_mut();
        pane.text_for = Some(to);
        let name = pane.name.clone();
        pane.send(Request::named(name, Act::Peek { offset: 0, rows }));
    }

    /// Session `name` tells the user nothing from here on, or does again; the window says which.
    pub(super) fn toggle_mute(&mut self, name: &str) {
        let Some(muted) = self.sidebar.list.by_name(name).map(|s| s.muted) else { return };
        self.conns.window.send(&Request::named(name, Act::Mute(!muted)));
        let words = if muted { lang::t().unmuted } else { lang::t().muted };
        self.tell(words(name), Tone::Look, TOLD_FOR);
    }

    fn clear_history(&mut self) {
        let pane = self.pane_mut();
        pane.send(Request::ClearHistory);
        pane.selection = None;
        self.go_to_bottom(self.panes.focus);
    }
}

/// The keys that scroll the focused pane.
impl View {
    /// `pages` pages down (up when negative), a line less than the screen each.
    fn scroll_pages(&mut self, pages: f64) {
        let page = self.pane().screen.as_ref().map_or(1.0, |s| (s.rows - s.above).max(2) as f64 - 1.0);
        self.scroll(self.panes.focus, pages * page, self.pointer.at);
    }

    fn scroll_to_top(&mut self) {
        let place = self.place();
        let (pane, shared) = self.parts();
        let max = pane.max_scroll(shared);
        pane.history.motion.jump(max, max);
        pane.follow_scroll(shared, &place);
        self.changed();
    }
}
