//! The panel with a picture on it, and the pointer over it. Main thread only.
#![allow(
    unsafe_code,
    reason = "an untyped content of a layer and a monitor of events"
)]

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use accesskit_macos::SubclassingAdapter;
use audie_overlay::{Control, Picture, PointerEvent, Spot};
use audie_overlay_access::{Buttons, Place};
use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSScreen};
use objc2_core_foundation::CFType;
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSSize, ns_string};
use objc2_quartz_core::{CALayer, CATransaction};

use super::image::image;
use super::panel::{BarPanel, open};
use crate::Pointer;
use crate::placement::{Area, Placement, is_solid};
use crate::screen::Display;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Button {
    Pressed,
    Released,
}

struct Up {
    placement: Placement,
    picture: Picture,
    /// Tells the moves of the pointer over the other apps.
    monitor: Option<Retained<AnyObject>>,
}

pub(crate) struct Surface {
    panel: Retained<BarPanel>,
    layer: Retained<CALayer>,
    buttons: Buttons,
    adapter: SubclassingAdapter,
    pointer: Pointer,
    up: Option<Up>,
    /// The pointer is on the bar.
    inside: bool,
    /// The button went down on the bar, which keeps the pointer until it goes up.
    pressed: bool,
    main: MainThreadMarker,
}

impl Surface {
    pub(crate) fn new(pointer: Pointer, main: MainThreadMarker) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|this| {
            let buttons = Buttons::default();
            let (panel, layer, adapter) =
                open(Weak::clone(this), Arc::clone(&pointer), &buttons, main);
            RefCell::new(Self {
                panel,
                layer,
                buttons,
                adapter,
                pointer,
                up: None,
                inside: false,
                pressed: false,
                main,
            })
        })
    }

    pub(crate) fn show(
        this: &Rc<RefCell<Self>>,
        picture: Picture,
        controls: Vec<Control>,
        spot: Spot,
        display: Display,
    ) {
        this.borrow_mut().put(picture, controls, spot, display);
        let monitored = this
            .borrow()
            .up
            .as_ref()
            .is_none_or(|up| up.monitor.is_some());
        if !monitored {
            let monitor = follow(Rc::downgrade(this));
            if let Some(up) = &mut this.borrow_mut().up {
                up.monitor = monitor;
            }
        }
        // The bar may have come under a pointer that is not moving.
        Self::pointer(this, None);
    }

    fn put(&mut self, picture: Picture, controls: Vec<Control>, spot: Spot, display: Display) {
        let (Some(image), Some(free)) = (image(&picture), free_area(display.id, self.main)) else {
            tracing::warn!("no picture or no screen for the bar");
            return;
        };
        let size = (picture.width, picture.height);
        let placement = Placement::new(size, display.scale, spot, free);
        let frame = rect(placement.panel);
        if self.panel.frame() != frame {
            self.panel.setFrame_display(frame, false);
        }
        let image: &CFType = &image;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setFrame(rect(placement.picture));
        self.layer.setContentsScale(placement.scale);
        // SAFETY: an image is one of the types a layer takes.
        unsafe { self.layer.setContents(Some(image.as_ref())) };
        CATransaction::commit();
        let monitor = self.up.take().and_then(|up| up.monitor);
        if monitor.is_none() {
            // In front of the others without the app coming to the front.
            self.panel.orderFrontRegardless();
        }
        self.up = Some(Up {
            placement,
            picture,
            monitor,
        });
        self.name(
            controls,
            placement.of_buttons(self.panel.backingScaleFactor()),
        );
    }

    /// Nothing is done for it until something asks for the buttons the first time.
    fn name(&mut self, controls: Vec<Control>, place: Place) {
        if !self.buttons.set(controls, place) {
            return;
        }
        if let Some(events) = self.adapter.update_if_active(|| self.buttons.tree()) {
            events.raise();
        }
    }

    pub(crate) fn hide(&mut self) {
        self.panel.orderOut(None);
        self.panel.setIgnoresMouseEvents(true);
        // SAFETY: a layer takes no content at all.
        unsafe { self.layer.setContents(None) };
        if let Some(monitor) = self.up.take().and_then(|up| up.monitor) {
            // SAFETY: what `addGlobalMonitor` gave back, removed once.
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
        self.inside = false;
        self.pressed = false;
        self.name(Vec::new(), Place::WHOLE);
    }

    /// Looks where the pointer is, and tells the bar if it is or was over it.
    pub(super) fn pointer(this: &Rc<RefCell<Self>>, button: Option<Button>) {
        // AppKit may send an event from inside a call to it. The next one says the same.
        let Ok(mut surface) = this.try_borrow_mut() else {
            return;
        };
        let events = surface.look(NSEvent::mouseLocation(), button);
        let pointer = Pointer::clone(&surface.pointer);
        drop(surface);
        events
            .into_iter()
            .flatten()
            .for_each(|event| pointer(event));
    }

    fn look(&mut self, at: NSPoint, button: Option<Button>) -> [Option<PointerEvent>; 2] {
        let Some(up) = &self.up else {
            return [None, None];
        };
        let (x, y) = up.placement.in_picture(at.x, at.y);
        let inside = is_solid(&up.picture, (x, y));
        let was_inside = std::mem::replace(&mut self.inside, inside);
        let press = match button {
            Some(Button::Pressed) => {
                self.pressed = true;
                Some(PointerEvent::Pressed { x, y })
            }
            Some(Button::Released) => {
                self.pressed = false;
                Some(PointerEvent::Released { x, y })
            }
            None => None,
        };
        // A panel that let go in the middle of a press would never see its end.
        self.panel.setIgnoresMouseEvents(!inside && !self.pressed);
        let place = if inside {
            press.is_none().then_some(PointerEvent::Moved { x, y })
        } else {
            was_inside.then_some(PointerEvent::Left)
        };
        [press, place]
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.hide();
        self.panel.close();
    }
}

/// Calls back at each move of the pointer over another app. It needs no permission, unlike the keys.
fn follow(surface: Weak<RefCell<Surface>>) -> Option<Retained<AnyObject>> {
    let moved = RcBlock::new(move |_| {
        if let Some(surface) = surface.upgrade() {
            Surface::pointer(&surface, None);
        }
    });
    NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::MouseMoved, &moved)
}

/// What the Dock and the menu bar leave of a screen, or of the main one if it is gone.
fn free_area(id: u32, main: MainThreadMarker) -> Option<Area> {
    let number = |screen: &NSScreen| {
        screen
            .deviceDescription()
            .objectForKey(ns_string!("NSScreenNumber"))?
            .downcast::<NSNumber>()
            .ok()
            .map(|number| number.as_u32())
    };
    let screen = NSScreen::screens(main)
        .iter()
        .find(|screen| number(screen) == Some(id))
        .or_else(|| NSScreen::mainScreen(main))?;
    let free = screen.visibleFrame();
    Some(Area {
        x: free.origin.x,
        y: free.origin.y,
        width: free.size.width,
        height: free.size.height,
    })
}

fn rect(area: Area) -> NSRect {
    NSRect::new(
        NSPoint::new(area.x, area.y),
        NSSize::new(area.width, area.height),
    )
}
