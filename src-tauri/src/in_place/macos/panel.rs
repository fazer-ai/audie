//! The native panel that draws the highlight over the source app.
//!
//! A borderless `NSPanel` that never activates and lets every click through,
//! sized to the shapes it draws (one `NSBox` each) and ordered right above
//! the source window at the normal level. Windows over the source window
//! then cover the highlight too, which a floating level would not do. It
//! joins every Space and full screen apps, since the source may be in one.
//!
//! Touched only on the main thread: the worker sends each frame with
//! `run_on_main_thread`.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSColor, NSColorSpace, NSNormalWindowLevel, NSPanel,
    NSTitlePosition, NSView, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::super::geometry::{needs_outline, Layout, Rect, Rgba};

struct Painter {
    panel: Retained<NSPanel>,
    content: Retained<NSView>,
    boxes: Vec<Retained<NSBox>>,
    /// The outer ring of each box's outline, when it has one.
    rings: Vec<Retained<NSBox>>,
}

thread_local! {
    static PAINTER: RefCell<Option<Painter>> = const { RefCell::new(None) };
}

/// The system's selection color now, in sRGB. The source text stays
/// selected while it is read, so this is what sits under the highlight.
fn selection_color() -> Option<Rgba> {
    let color = NSColor::selectedTextBackgroundColor()
        .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some(Rgba {
        r: color.redComponent(),
        g: color.greenComponent(),
        b: color.blueComponent(),
        a: color.alphaComponent(),
    })
}

fn new_box(mtm: MainThreadMarker) -> Retained<NSBox> {
    let shape = NSBox::initWithFrame(NSBox::alloc(mtm), ns_rect(Rect::new(0.0, 0.0, 1.0, 1.0)));
    shape.setBoxType(NSBoxType::Custom);
    shape.setTitlePosition(NSTitlePosition::NoTitle);
    shape.setBorderWidth(0.0);
    shape.setBorderColor(&NSColor::clearColor());
    shape.setTransparent(false);
    shape
}

fn ns_color(c: Rgba) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(c.r, c.g, c.b, c.a)
}

fn ns_rect(r: Rect) -> NSRect {
    NSRect::new(NSPoint::new(r.x, r.y), NSSize::new(r.w, r.h))
}

impl Painter {
    fn new(mtm: MainThreadMarker) -> Self {
        let frame = ns_rect(Rect::new(0.0, 0.0, 1.0, 1.0));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setFloatingPanel(false);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setLevel(NSNormalWindowLevel);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
        panel.setContentView(Some(&content));
        Self {
            panel,
            content,
            boxes: Vec::new(),
            rings: Vec::new(),
        }
    }

    fn draw(&mut self, mtm: MainThreadMarker, layout: &Layout, window_id: u32) {
        while self.boxes.len() < layout.shapes.len() {
            let shape = new_box(mtm);
            self.content.addSubview(&shape);
            self.boxes.push(shape);
            let ring = new_box(mtm);
            ring.setFillColor(&NSColor::clearColor());
            ring.setHidden(true);
            self.content.addSubview(&ring);
            self.rings.push(ring);
        }
        // Read at every frame: the user may change the accent color, or the
        // appearance, while a read goes on.
        let selection = selection_color();
        for (i, (shape, ring)) in self.boxes.iter().zip(&self.rings).enumerate() {
            match layout.shapes.get(i) {
                Some(s) => {
                    shape.setFrame(ns_rect(s.frame));
                    shape.setCornerRadius(s.radius);
                    shape.setFillColor(&ns_color(s.color));
                    let outline = s
                        .outline
                        .filter(|_| selection.is_some_and(|sel| needs_outline(s.color, sel)));
                    match outline {
                        Some(o) => {
                            shape.setBorderWidth(o.width);
                            shape.setBorderColor(&ns_color(o.inner));
                            ring.setFrame(ns_rect(s.frame.outset(o.width, o.width)));
                            ring.setCornerRadius(s.radius + o.width);
                            ring.setBorderWidth(o.width);
                            ring.setBorderColor(&ns_color(o.outer));
                            ring.setHidden(false);
                        }
                        None => {
                            shape.setBorderWidth(0.0);
                            shape.setBorderColor(&NSColor::clearColor());
                            ring.setHidden(true);
                        }
                    }
                    shape.setHidden(false);
                }
                None => {
                    shape.setHidden(true);
                    ring.setHidden(true);
                }
            }
        }
        self.panel.setFrame_display(ns_rect(layout.frame), true);
        // Right above the source window, at every frame: the source app may
        // have been raised or another window moved over it since.
        self.panel
            .orderWindow_relativeTo(NSWindowOrderingMode::Above, window_id as isize);
    }

    fn hide(&self) {
        self.panel.orderOut(None);
    }
}

/// Draws a frame (`Some`) or hides the panel (`None`). Main thread only.
pub fn apply(mtm: MainThreadMarker, frame: Option<(Layout, u32)>) {
    PAINTER.with(|cell| {
        let mut painter = cell.borrow_mut();
        match frame {
            Some((layout, window_id)) => painter
                .get_or_insert_with(|| Painter::new(mtm))
                .draw(mtm, &layout, window_id),
            None => {
                if let Some(p) = painter.as_ref() {
                    p.hide();
                }
            }
        }
    });
}
