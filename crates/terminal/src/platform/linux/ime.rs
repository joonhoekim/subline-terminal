//! Input methods through text-input-v3: what the compositor (or ibus, fcitx) commits goes to the
//! session as typed, and the text being composed is drawn at the cursor until then.

use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_client::{Connection, QueueHandle};
use wayland_protocols::wp::text_input::zv3::client::{
    zwp_text_input_manager_v3::ZwpTextInputManagerV3,
    zwp_text_input_v3::{ContentHint, ContentPurpose, Event, ZwpTextInputV3},
};

use super::App;

pub struct TextInputData;

#[derive(Default)]
pub struct Ime {
    pub input: Option<ZwpTextInputV3>,
    active: bool,
    pending_preedit: Option<String>,
    pending_commit: Option<String>,
    pub cursor: Option<(i32, i32, i32, i32)>,
}

impl Ime {
    /// Where the cursor is, in surface coordinates, for the candidate window; told when it moves.
    pub fn set_cursor(&mut self, rect: (i32, i32, i32, i32)) {
        if self.cursor == Some(rect) {
            return;
        }
        self.cursor = Some(rect);
        if self.active
            && let Some(input) = &self.input
        {
            input.set_cursor_rectangle(rect.0, rect.1, rect.2, rect.3);
            input.commit();
        }
    }

    /// What is being composed dropped, the view having taken it as typed: turned off and on.
    pub fn discard(&mut self) {
        (self.pending_preedit, self.pending_commit) = (None, None);
        if self.active {
            self.disable();
            self.enable();
        }
    }

    fn enable(&mut self) {
        let Some(input) = &self.input else { return };
        self.active = true;
        input.enable();
        input.set_content_type(ContentHint::None, ContentPurpose::Terminal);
        if let Some((x, y, w, h)) = self.cursor {
            input.set_cursor_rectangle(x, y, w, h);
        }
        input.commit();
    }

    fn disable(&mut self) {
        let Some(input) = &self.input else { return };
        self.active = false;
        input.disable();
        input.commit();
    }
}

impl Dispatch2<ZwpTextInputManagerV3, App> for TextInputData {
    fn event(&self, _: &mut App, _: &ZwpTextInputManagerV3, _: <ZwpTextInputManagerV3 as wayland_client::Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
}

impl Dispatch2<ZwpTextInputV3, App> for TextInputData {
    fn event(&self, app: &mut App, _: &ZwpTextInputV3, event: Event, _: &Connection, _: &QueueHandle<App>) {
        match event {
            Event::Enter { .. } => app.ime.enable(),
            Event::Leave { .. } => {
                app.ime.disable();
                app.view.input_method_gone();
                app.apply();
            }
            Event::PreeditString { text, .. } => app.ime.pending_preedit = Some(text.unwrap_or_default()),
            Event::CommitString { text } => app.ime.pending_commit = text,
            Event::Done { .. } => {
                let preedit = app.ime.pending_preedit.take().unwrap_or_default();
                let commit = app.ime.pending_commit.take();
                if let Some(web) = app.web.as_mut().filter(|web| web.keys) {
                    if web.picking.compose(&preedit, commit.as_deref()) {
                        app.draw_web_soon();
                    } else if let Some(text) = commit {
                        web.commit(text);
                    }
                } else {
                    app.view.input_method(preedit, commit);
                }
                app.apply();
            }
            _ => {}
        }
    }
}
