//! The clipboard: pasting what another app copied (Ctrl+Shift+V, Shift+Insert). Dragging is
//! not taken.

use std::io::{BufRead, BufReader};

use smithay_client_toolkit::{
    data_device_manager::{
        WritePipe,
        data_device::DataDeviceHandler,
        data_offer::{DataOfferHandler, DragOffer},
        data_source::DataSourceHandler,
    },
    reexports::calloop::PostAction,
};
use wayland_client::{
    Connection, QueueHandle,
    protocol::{wl_data_device::WlDataDevice, wl_data_device_manager::DndAction, wl_data_source::WlDataSource, wl_surface::WlSurface},
};

use crate::App;

pub const TEXT: &[&str] = &["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];

impl App {
    /// Pasted text as the program expects it: lines end in CR, and inside brackets when it
    /// asked for them (an end bracket in the text is dropped so it cannot end them early).
    pub fn paste(&mut self, text: String) {
        let bracketed = self.screen.as_ref().is_some_and(|s| s.modes.bracketed_paste);
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        let bytes = if bracketed { format!("\x1b[200~{}\x1b[201~", text.replace("\x1b[201~", "")) } else { text };
        self.typed(bytes.into_bytes());
    }

    /// Reads the clipboard's text, then hands it to the session.
    pub fn paste_clipboard(&mut self) {
        let Some(offer) = self.data_device.as_ref().and_then(|d| d.data().selection_offer()) else { return };
        let Some(mime) = offer.with_mime_types(|types| TEXT.iter().find(|t| types.iter().any(|m| m == *t)).map(|t| t.to_string())) else { return };
        let Ok(pipe) = offer.receive(mime) else { return };
        let mut data = Vec::new();
        let _ = self.loop_handle.insert_source(pipe, move |_, file, app: &mut App| {
            // Safety: the file stays open; it is only read here.
            let mut reader = BufReader::new(unsafe { file.get_mut() });
            match reader.fill_buf() {
                Ok([]) => {
                    app.paste(String::from_utf8_lossy(&data).into_owned());
                    PostAction::Remove
                }
                Ok(buf) => {
                    let n = buf.len();
                    data.extend_from_slice(buf);
                    reader.consume(n);
                    PostAction::Continue
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => PostAction::Continue,
                Err(_) => PostAction::Remove,
            }
        });
    }
}

impl DataDeviceHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, _: f64, _: f64, _: &WlSurface) {}

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, _: f64, _: f64) {}

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
}

impl DataOfferHandler for App {
    fn source_actions(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}

    fn selected_action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
}

impl DataSourceHandler for App {
    fn accept_mime(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: Option<String>) {}

    fn send_request(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource, _: String, pipe: WritePipe) {
        let Some((_, text)) = self.copied.as_ref().filter(|(s, _)| s.inner() == source) else { return };
        let text = text.clone();
        // Written on a thread of its own: a large selection would fill the pipe and wait for the reader.
        std::thread::spawn(move || {
            let mut file = std::fs::File::from(std::os::fd::OwnedFd::from(pipe));
            let _ = std::io::Write::write_all(&mut file, text.as_bytes());
        });
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        if self.copied.as_ref().is_some_and(|(s, _)| s.inner() == source) {
            self.copied = None;
        }
    }

    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}
