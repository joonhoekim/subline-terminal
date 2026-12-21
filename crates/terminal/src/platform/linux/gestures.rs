//! A touchpad's pinch (zwp_pointer_gestures_v1): it magnifies the view about where it began; moving is two
//! fingers scrolling. Three fingers or more are the compositor's.

use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_client::{Connection, Proxy, QueueHandle};
use wayland_protocols::wp::pointer_gestures::zv1::client::{
    zwp_pointer_gesture_pinch_v1::{Event, ZwpPointerGesturePinchV1},
    zwp_pointer_gestures_v1::ZwpPointerGesturesV1,
};

use super::App;

pub struct GestureData;

/// The pinch going on: the scale libinput last told, against the fingers' spread when it began.
#[derive(Default)]
pub struct Pinch {
    pub object: Option<ZwpPointerGesturePinchV1>,
    scale: Option<f64>,
}

impl Dispatch2<ZwpPointerGesturesV1, App> for GestureData {
    fn event(&self, _: &mut App, _: &ZwpPointerGesturesV1, _: <ZwpPointerGesturesV1 as Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
}

impl Dispatch2<ZwpPointerGesturePinchV1, App> for GestureData {
    fn event(&self, app: &mut App, _: &ZwpPointerGesturePinchV1, event: Event, _: &Connection, _: &QueueHandle<App>) {
        if app.web.is_some() {
            return;
        }
        match event {
            Event::Begin { .. } => {
                app.pinch.scale = Some(1.0);
                app.panning = false;
                app.view.magnify_begin(app.pointer_at);
            }
            Event::Update { scale, .. } => {
                let Some(last) = app.pinch.scale.replace(scale) else { return };
                app.view.magnify(scale / last.max(f64::EPSILON) - 1.0);
            }
            Event::End { .. } => {
                if app.pinch.scale.take().is_some() {
                    app.view.magnify_end();
                }
            }
            _ => return,
        }
        app.apply();
    }
}
