use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use audie_overlay::{BarWindow, Control, Picture, PointerEvent, Spot};
use audie_platform::PlatformError;

use super::access::{Access, Tell};
use super::image::Image;
use super::orders::{Mailbox, Order};
use super::place::Screen;
use crate::sys::bar::Panel;

/// The bar on Ubuntu, on the main screen.
pub struct LinuxBar {
    mailbox: Arc<Mailbox>,
    scale: Arc<Scale>,
}

/// Read by whoever draws, written by the thread of the window.
struct Scale(AtomicU64);

impl Scale {
    fn of(screen: &Screen) -> Self {
        Self(AtomicU64::new(screen.scale.to_bits()))
    }

    fn set(&self, screen: &Screen) {
        self.0.store(screen.scale.to_bits(), Ordering::Relaxed);
    }

    fn get(&self) -> f64 {
        f64::from_bits(self.0.load(Ordering::Relaxed))
    }
}

impl LinuxBar {
    /// The window starts hidden. This can wait a few seconds for GNOME, so it is not for the thread
    /// of the app's own windows. `on_pointer` runs on threads of its own.
    ///
    /// `Unsupported` where there is no such window: a session with no XWayland, or with the version
    /// that ends the whole desktop when a window is shown (Ubuntu 26.04 before the correction).
    pub fn open(
        on_pointer: impl Fn(PointerEvent) + Send + Sync + 'static,
    ) -> Result<Self, PlatformError> {
        let tell: Tell = Arc::new(on_pointer);
        let panel = Panel::open(crate::current_session())?;
        let screen = panel.screen().map_err(|error| PlatformError::Failed {
            detail: format!("the screens: {error}"),
        })?;
        let bar = Self {
            mailbox: Arc::default(),
            scale: Arc::new(Scale::of(&screen)),
        };
        bar.listen(Arc::clone(&panel), Arc::clone(&tell))?;
        bar.draw(panel, screen, Access::new(tell))?;
        Ok(bar)
    }

    fn listen(&self, panel: Arc<Panel>, tell: Tell) -> Result<(), PlatformError> {
        let mailbox = Arc::clone(&self.mailbox);
        spawn("audie-bar-pointer", move || {
            let on_screens = || mailbox.write(|orders| orders.screens_changed = true);
            if let Err(error) = panel.listen(|event| tell(event), on_screens) {
                tracing::warn!(%error, "the bar no longer sees the pointer");
            }
        })
    }

    fn draw(
        &self,
        panel: Arc<Panel>,
        mut screen: Screen,
        mut access: Access,
    ) -> Result<(), PlatformError> {
        let mailbox = Arc::clone(&self.mailbox);
        let scale = Arc::clone(&self.scale);
        spawn("audie-bar", move || {
            let mut up = false;
            loop {
                let orders = mailbox.take();
                if orders.close {
                    log("close", panel.destroy());
                    return;
                }
                let appears = !up && matches!(orders.next, Some(Order::Show { .. }));
                if orders.screens_changed || appears {
                    // The dock may have moved since the last time, which is not said.
                    match panel.screen() {
                        Ok(now) => screen = now,
                        Err(error) => tracing::debug!(%error, "the screens did not answer"),
                    }
                    scale.set(&screen);
                }
                match orders.next {
                    Some(Order::Show {
                        image,
                        controls,
                        spot,
                    }) => {
                        let size = (image.width.into(), image.height.into());
                        let corner = screen.corner(size, spot);
                        log("show", panel.show(&image, corner));
                        access.show(controls, corner, size);
                        up = true;
                    }
                    Some(Order::Hide) => {
                        log("hide", panel.hide());
                        access.hide();
                        up = false;
                    }
                    None => {}
                }
            }
        })
    }
}

impl BarWindow for LinuxBar {
    fn scale(&self) -> f64 {
        self.scale.get()
    }

    fn show(&mut self, picture: Picture, controls: Vec<Control>, spot: Spot) {
        let Some(image) = Image::new(&picture) else {
            tracing::warn!(?picture, "a picture of the wrong size");
            return;
        };
        let next = Order::Show {
            image,
            controls,
            spot,
        };
        self.mailbox.write(|orders| orders.next = Some(next));
    }

    fn hide(&mut self) {
        self.mailbox.write(|orders| orders.next = Some(Order::Hide));
    }
}

impl Drop for LinuxBar {
    fn drop(&mut self) {
        self.mailbox.write(|orders| orders.close = true);
    }
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) -> Result<(), PlatformError> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(run)
        .map(drop)
        .map_err(|error| PlatformError::Failed {
            detail: format!("a thread of the bar: {error}"),
        })
}

/// The X server can go away at any time, and the bar is not worth more than a line about it.
fn log(what: &str, done: Result<(), Box<dyn std::error::Error + Send + Sync>>) {
    if let Err(error) = done {
        tracing::warn!(%error, "the bar did not {what}");
    }
}
