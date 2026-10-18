//! Fractional scales (wp_fractional_scale_v1): the buffer is drawn at the scale the compositor
//! prefers, 1.25 or 1.5 as well as 2, and shown at the window's size through a viewport.

use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_client::{Connection, Proxy, QueueHandle};
use wayland_protocols::wp::{
    fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        wp_fractional_scale_v1::{Event, WpFractionalScaleV1},
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};

use super::App;

pub struct ScaleData;

/// The surface's fractional scale and viewport, when the compositor has both.
pub struct Fractional {
    pub _scale: WpFractionalScaleV1,
    pub viewport: WpViewport,
}

impl Dispatch2<WpFractionalScaleManagerV1, App> for ScaleData {
    fn event(&self, _: &mut App, _: &WpFractionalScaleManagerV1, _: <WpFractionalScaleManagerV1 as Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
}

impl Dispatch2<WpViewporter, App> for ScaleData {
    fn event(&self, _: &mut App, _: &WpViewporter, _: <WpViewporter as Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
}

impl Dispatch2<WpViewport, App> for ScaleData {
    fn event(&self, _: &mut App, _: &WpViewport, _: <WpViewport as Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
}

impl Dispatch2<WpFractionalScaleV1, App> for ScaleData {
    fn event(&self, app: &mut App, _: &WpFractionalScaleV1, event: Event, _: &Connection, _: &QueueHandle<App>) {
        if let Event::PreferredScale { scale } = event {
            app.view.set_scale(scale as f64 / 120.0);
            app.apply();
        }
    }
}
