//! The panel on screen. Main thread only.
#![allow(unsafe_code, reason = "a window has to be told who releases it")]

use audie_inplace::color::Rgba;
use audie_inplace::layout::Layout;
use audie_inplace::space::{AxPoints, Rect};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSColorSpace, NSNormalWindowLevel, NSPanel, NSView,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::NSArray;
use objc2_quartz_core::{CALayer, CATransaction};

use super::layers::layers;
use super::{Mac, windows};
use crate::host::WindowNumber;
use crate::marker::{marks, on_whole_points};

/// A window with no border that never takes the focus and lets every click through, at the level of
/// ordinary windows: one that covers the source then covers the highlight too. It is in every space
/// and over full screen apps, since the source may be in one.
pub(crate) struct Painter {
    panel: Retained<NSPanel>,
    layer: Retained<CALayer>,
}

impl Painter {
    pub(crate) fn new(main: MainThreadMarker) -> Self {
        let frame = CGRect::new(CGPoint::ZERO, CGSize::new(1.0, 1.0));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(main),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: it is owned here, and released when this is dropped.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setFloatingPanel(false);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setLevel(NSNormalWindowLevel);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        let content = NSView::initWithFrame(NSView::alloc(main), frame);
        let layer = CALayer::new();
        // In this order the layer is ours, and AppKit never draws in it.
        content.setLayer(Some(&layer));
        content.setWantsLayer(true);
        panel.setContentView(Some(&content));
        Self { panel, layer }
    }

    /// The move of the window and what is in it go in one transaction, and nothing draws in a
    /// buffer of the window: apart, a word shows for an instant cut to the window of the last one.
    pub(crate) fn show(&mut self, layout: &Layout<AxPoints>, over: WindowNumber) {
        let layout = on_whole_points(layout);
        // Asked at every frame: the person may change it while the reading goes on.
        let marks = marks(&layout.shapes, selection_color(), &Mac);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.panel
            .setFrame_display(in_appkit(layout.frame, windows::main_height()), false);
        // Of the screen it is on now.
        let scale = self.panel.backingScaleFactor();
        let layers = NSArray::from_retained_slice(&layers(&marks, layout.frame.h, scale));
        // SAFETY: the layers were just made, and are in no other tree.
        unsafe { self.layer.setSublayers(Some(&layers)) };
        self.put_above(over);
        CATransaction::commit();
    }

    pub(crate) fn put_above(&self, window: WindowNumber) {
        self.panel
            .orderWindow_relativeTo(NSWindowOrderingMode::Above, window.0 as isize);
    }

    pub(crate) fn hide(&self) {
        self.panel.orderOut(None);
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        self.panel.close();
    }
}

/// AppKit counts from the bottom of the main screen, upwards.
fn in_appkit(rect: Rect<AxPoints>, main_height: f64) -> CGRect {
    CGRect::new(
        CGPoint::new(rect.x, main_height - rect.max_y()),
        CGSize::new(rect.w, rect.h),
    )
}

/// The color the system selects in: the text stays selected while it is read, so this is what is
/// under the highlight.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_counts_from_the_bottom_of_the_main_screen() {
        let word = Rect::new(150.0, 100.0, 40.0, 14.0);
        let frame = in_appkit(word, 1000.0);
        assert_eq!(frame.origin, CGPoint::new(150.0, 886.0));
        assert_eq!(frame.size, CGSize::new(40.0, 14.0));
        // A screen above the main one has negative tops, and is past its height.
        let above = in_appkit(Rect::new(0.0, -500.0, 10.0, 20.0), 1000.0);
        assert_eq!(above.origin.y, 1480.0);
    }
}
