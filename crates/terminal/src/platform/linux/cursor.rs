//! The pointer's shape (wp_cursor_shape_v1). Where the compositor has no such global the pointer
//! stays as the compositor shows it.

use smithay_client_toolkit::seat::pointer::cursor_shape::CursorShapeManager;
use subline_terminal_core::view::PointerShape;
use wayland_client::{QueueHandle, globals::GlobalList, protocol::wl_pointer::WlPointer};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1};

use super::App;

pub struct Cursor {
    manager: Option<CursorShapeManager>,
    device: Option<WpCursorShapeDeviceV1>,
    /// The serial of the pointer's latest entering, which setting a shape answers.
    entered: Option<u32>,
    shape: PointerShape,
}

impl Cursor {
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<App>) -> Self {
        Self { manager: CursorShapeManager::bind(globals, qh).ok(), device: None, entered: None, shape: PointerShape::default() }
    }

    pub fn attach(&mut self, pointer: &WlPointer, qh: &QueueHandle<App>) {
        self.device = self.manager.as_ref().map(|m| m.get_shape_device(pointer, qh));
    }

    pub fn detach(&mut self) {
        self.entered = None;
        if let Some(device) = self.device.take() {
            device.destroy();
        }
    }

    pub fn entered(&mut self, serial: u32) {
        self.entered = Some(serial);
        self.set();
    }

    pub fn shape(&mut self, shape: PointerShape) {
        self.shape = shape;
        self.set();
    }

    fn set(&self) {
        let (Some(device), Some(serial)) = (&self.device, self.entered) else { return };
        device.set_shape(
            serial,
            match self.shape {
                PointerShape::Usual => Shape::Default,
                PointerShape::Columns => Shape::EwResize,
                PointerShape::Rows => Shape::NsResize,
            },
        );
    }
}
