//! The clipboard: pasting what another app copied (Ctrl+Shift+V, Shift+Insert). Pictures can also
//! be dropped, and files of any kind on a window on another machine.

use std::io::{BufRead, BufReader};

use smithay_client_toolkit::{
    data_device_manager::{
        WritePipe,
        data_device::DataDeviceHandler,
        data_offer::{DataOfferHandler, DragOffer},
        data_source::DataSourceHandler,
    },
    primary_selection::{device::PrimarySelectionDeviceHandler, selection::PrimarySelectionSourceHandler},
    reexports::{
        calloop::PostAction,
        protocols::wp::primary_selection::zv1::client::{
            zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1, zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1,
        },
    },
};
use wayland_client::{
    Connection, QueueHandle,
    protocol::{wl_data_device::WlDataDevice, wl_data_device_manager::DndAction, wl_data_source::WlDataSource, wl_surface::WlSurface},
};

use super::App;
use crate::attachment::{LIMIT, Source, local_files, paste_all};

const FILES: &str = "text/uri-list";

/// The type to read a picture or files as. A window on another machine (`away`) takes the files
/// first: a picture's file is copied as it is.
fn picture_type(types: &[String], away: bool) -> Option<String> {
    if away && types.iter().any(|t| t == FILES) {
        return Some(FILES.into());
    }
    ["image/png", "image/jpeg", "image/webp", "image/gif", "image/tiff", "image/bmp", "image/x-icon", FILES]
        .iter()
        .find(|t| types.iter().any(|m| m == **t))
        .map(|s| s.to_string())
}

pub const TEXT: &[&str] = &["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];

impl App {
    /// Pasting a picture keeps its preview in the window.
    pub fn paste_clipboard(&mut self) {
        let Some(offer) = self.data_device.as_ref().and_then(|d| d.data().selection_offer()) else { return };
        // Files with text are pasted as text here. On another machine their paths say nothing.
        let away = self.view.on_another_machine();
        let texts = |types: &[String]| types.iter().any(|t| TEXT.contains(&t.as_str()));
        if let Some(mime) = offer.with_mime_types(|types| picture_type(types, away).filter(|mime| mime != FILES || away || !texts(types)))
            && let Ok(pipe) = offer.receive(mime.clone())
        {
            return self.paste_from(pipe, Some(mime), None);
        }
        self.paste_text();
    }

    /// The clipboard's text, handed to the session.
    fn paste_text(&mut self) {
        let Some(offer) = self.data_device.as_ref().and_then(|d| d.data().selection_offer()) else { return };
        let Some(mime) = offer.with_mime_types(|types| TEXT.iter().find(|t| types.iter().any(|m| m == *t)).map(|t| t.to_string())) else { return };
        let Ok(pipe) = offer.receive(mime) else { return };
        self.paste_from(pipe, None, None);
    }

    /// Reads the primary selection's text (a middle click), then hands it to the session.
    pub fn paste_primary(&mut self) {
        let Some(offer) = self.primary_device.as_ref().and_then(|d| d.data().selection_offer()) else { return };
        let Some(mime) = offer.with_mime_types(|types| TEXT.iter().find(|t| types.iter().any(|m| m == *t)).map(|t| t.to_string())) else { return };
        let Ok(pipe) = offer.receive(mime) else { return };
        self.paste_from(pipe, None, None);
    }

    /// The text on the clipboard, offered to whoever pastes.
    pub fn set_clipboard(&mut self, text: String) {
        let (Some(manager), Some(device)) = (&self.data_devices, &self.data_device) else { return };
        let source = manager.create_copy_paste_source(&self.qh, TEXT.iter().copied());
        source.set_selection(device, self.serial);
        self.copied = Some((source, text));
    }

    /// The selection's text as the primary selection.
    pub fn set_primary(&mut self, text: String) {
        let (Some(manager), Some(device)) = (&self.primary, &self.primary_device) else { return };
        let source = manager.create_selection_source(&self.qh, TEXT.iter().copied());
        source.set_selection(device, self.serial);
        self.primary_text = Some((source, text));
    }

    fn paste_from(&mut self, pipe: smithay_client_toolkit::data_device_manager::ReadPipe, mime: Option<String>, drag: Option<DragOffer>) {
        let mut data = Vec::new();
        let _ = self.loop_handle.insert_source(pipe, move |_, file, app: &mut App| {
            // Safety: the file stays open; it is only read here.
            let mut reader = BufReader::new(unsafe { file.get_mut() });
            match reader.fill_buf() {
                Ok([]) => {
                    if let Some(mime) = &mime {
                        let away = app.view.on_another_machine();
                        let sources = if mime == FILES {
                            local_files(String::from_utf8_lossy(&data).lines(), away)
                        } else {
                            vec![Source::Bytes(std::mem::take(&mut data))]
                        };
                        let taken = paste_all(sources, &mut app.view, drag.as_ref().map(|d| (d.x, d.y)));
                        // Addresses of the web are a list of addresses too.
                        if !taken && away && drag.is_none() {
                            app.paste_text();
                        }
                        if let Some(offer) = &drag {
                            offer.finish();
                            offer.destroy();
                        }
                    } else {
                        app.view.paste(String::from_utf8_lossy(&data).into_owned());
                    }
                    app.apply();
                    PostAction::Remove
                }
                Ok(buf) => {
                    let n = buf.len();
                    if mime.is_some() && data.len() + n > LIMIT {
                        app.view.large_picture(LIMIT);
                        app.apply();
                        if let Some(offer) = &drag {
                            offer.destroy();
                        }
                        return PostAction::Remove;
                    }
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

impl PrimarySelectionDeviceHandler for App {
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &ZwpPrimarySelectionDeviceV1) {}
}

impl PrimarySelectionSourceHandler for App {
    fn send_request(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &ZwpPrimarySelectionSourceV1, _: String, pipe: WritePipe) {
        let Some((_, text)) = self.primary_text.as_ref().filter(|(s, _)| s.inner() == source) else { return };
        let text = text.clone();
        std::thread::spawn(move || {
            let mut file = std::fs::File::from(std::os::fd::OwnedFd::from(pipe));
            let _ = std::io::Write::write_all(&mut file, text.as_bytes());
        });
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &ZwpPrimarySelectionSourceV1) {
        if self.primary_text.as_ref().is_some_and(|(s, _)| s.inner() == source) {
            self.primary_text = None;
        }
    }
}

impl DataDeviceHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, _: f64, _: f64, _: &WlSurface) {
        if let Some(offer) = self.data_device.as_ref().and_then(|d| d.data().drag_offer()) {
            offer.accept_mime_type(offer.serial, offer.with_mime_types(|types| picture_type(types, self.view.on_another_machine())));
            offer.set_actions(DndAction::Copy, DndAction::Copy);
        }
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, _: f64, _: f64) {}

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        if let Some(offer) = self.data_device.as_ref().and_then(|d| d.data().drag_offer())
            && let Some(mime) = offer.with_mime_types(|types| picture_type(types, self.view.on_another_machine()))
            && let Ok(pipe) = offer.receive(mime.clone())
        {
            self.paste_from(pipe, Some(mime), Some(offer));
        }
    }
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
