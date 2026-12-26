use audie_overlay::{BarWindow, Picture, PointerEvent, Spot};
use audie_platform::PlatformError;

use super::image::Image;
use super::place::Place;
use crate::sys::bar::{Monitors, Order, Panel};

/// The bar on Windows: a layered window on a thread of its own, on the screen of the pointer.
///
/// Windows sends a click on a fully transparent pixel to the app below.
pub struct WindowsBar {
    place: Place,
    panel: Panel,
}

impl WindowsBar {
    /// The window starts hidden. `on_pointer` runs on its thread, so it has to be quick, and may
    /// still run for a moment after the bar is dropped.
    pub fn open(
        on_pointer: impl FnMut(PointerEvent) + Send + 'static,
    ) -> Result<Self, PlatformError> {
        Ok(Self {
            place: Place::default(),
            panel: Panel::open(Box::new(on_pointer))?,
        })
    }
}

impl BarWindow for WindowsBar {
    fn scale(&self) -> f64 {
        self.place
            .to_draw_for(&Monitors)
            .map_or(1.0, |screen| screen.scale())
    }

    fn show(&mut self, picture: Picture, spot: Spot) {
        let Some(image) = Image::new(&picture) else {
            tracing::warn!(?picture, "a picture of the wrong size");
            return;
        };
        let Some(screen) = self.place.show(&Monitors) else {
            tracing::debug!("no screen to show the bar on");
            return;
        };
        let corner = screen.corner((image.width, image.height), spot);
        self.panel.order(Order::Show { image, corner });
    }

    fn hide(&mut self) {
        self.place.hide();
        self.panel.order(Order::Hide);
    }
}
