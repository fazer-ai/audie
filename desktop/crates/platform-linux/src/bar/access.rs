//! The buttons of the bar on AT-SPI, for Orca.

use std::sync::Arc;

use accesskit_unix::Adapter;
use audie_overlay::{Control, PointerEvent};
use audie_overlay_access::{Buttons, Place, screen_rect};

pub(super) type Tell = Arc<dyn Fn(PointerEvent) + Send + Sync>;

/// AccessKit talks to AT-SPI from a thread of its own, and only while something asks the apps of the
/// session what is in them.
pub(super) struct Access {
    buttons: Buttons,
    tell: Tell,
    /// Only while the bar is up, so that no empty window is left behind.
    up: Option<Up>,
}

struct Up {
    adapter: Adapter,
    /// The corner and the size of the window.
    place: ((i32, i32), (i32, i32)),
}

impl Access {
    pub(super) fn new(tell: Tell) -> Self {
        Self {
            buttons: Buttons::default(),
            tell,
            up: None,
        }
    }

    /// In pixels of the X server.
    pub(super) fn show(&mut self, controls: Vec<Control>, corner: (i32, i32), size: (i32, i32)) {
        let changed = self.buttons.set(controls, Place::WHOLE);
        let place = (corner, size);
        let Some(up) = &mut self.up else {
            let mut adapter = self.open();
            let whole = screen_rect(corner, size);
            adapter.set_root_window_bounds(whole, whole);
            self.up = Some(Up { adapter, place });
            return;
        };
        if up.place != place {
            let whole = screen_rect(corner, size);
            up.adapter.set_root_window_bounds(whole, whole);
            up.place = place;
        }
        if changed {
            up.adapter.update_if_active(|| self.buttons.tree());
        }
    }

    pub(super) fn hide(&mut self) {
        self.up = None;
        let _changed = self.buttons.set(Vec::new(), Place::WHOLE);
    }

    fn open(&self) -> Adapter {
        let tell = Arc::clone(&self.tell);
        let presses = self.buttons.presses(move |event| tell(event));
        Adapter::new(self.buttons.clone(), presses, self.buttons.clone())
    }
}
