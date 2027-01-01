//! The window and its view, which are classes of their own because of what they must refuse: the
//! keyboard, always, and to wait for a first click that brings the app to the front.
#![allow(
    unsafe_code,
    reason = "classes of AppKit are defined with their methods"
)]

use std::cell::RefCell;
use std::rc::Weak;

use accesskit_macos::SubclassingAdapter;
use audie_overlay_access::{BAR, Buttons};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSPanel, NSStatusWindowLevel, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_foundation::{NSRect, NSString};
use objc2_quartz_core::CALayer;

use super::surface::{Button, Surface};
use crate::Pointer;

define_class!(
    // SAFETY: NSPanel has no rule for its subclasses that is broken here, and this one has no Drop.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "AudieBarPanel"]
    pub(super) struct BarPanel;

    impl BarPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
    }
);

define_class!(
    // SAFETY: NSView has no rule for its subclasses that is broken here, and this one has no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "AudieBarView"]
    #[ivars = Weak<RefCell<Surface>>]
    pub(super) struct BarView;

    impl BarView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, _event: &NSEvent) {
            self.tell(None);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.tell(None);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _event: &NSEvent) {
            self.tell(None);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            self.tell(Some(Button::Pressed));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            self.tell(Some(Button::Released));
        }
    }
);

impl BarView {
    fn tell(&self, button: Option<Button>) {
        if let Some(surface) = self.ivars().upgrade() {
            Surface::pointer(&surface, button);
        }
    }
}

/// The panel, out of sight, the layer the picture goes on, and what tells a screen reader of the
/// buttons on it.
pub(super) fn open(
    owner: Weak<RefCell<Surface>>,
    pointer: Pointer,
    buttons: &Buttons,
    main: MainThreadMarker,
) -> (Retained<BarPanel>, Retained<CALayer>, SubclassingAdapter) {
    let nowhere = NSRect::default();
    // SAFETY: the designated initializer of NSPanel, with arguments of its types.
    let panel: Retained<BarPanel> = unsafe {
        msg_send![
            BarPanel::alloc(main),
            initWithContentRect: nowhere,
            styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            backing: NSBackingStoreType::Buffered,
            defer: true
        ]
    };
    // SAFETY: the panel is kept by a reference of its own, which closing it must not take.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    // Nobody sees it, and a screen reader says it on the way to the buttons.
    panel.setTitle(&NSString::from_str(BAR));
    panel.setIgnoresMouseEvents(true);
    // A panel goes away with its app by default, and this app is never the one in front.
    panel.setHidesOnDeactivate(false);
    panel.setExcludedFromWindowsMenu(true);
    panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
    panel.setLevel(NSStatusWindowLevel);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );

    let view = BarView::alloc(main).set_ivars(owner);
    // SAFETY: the designated initializer of NSView, with an argument of its type.
    let view: Retained<BarView> = unsafe { msg_send![super(view), initWithFrame: nowhere] };
    let presses = buttons.presses(move |event| pointer(event));
    // SAFETY: the view is alive, and the adapter keeps a reference of its own to it. Nothing observes
    // it yet, which is when its class may still change.
    let adapter = unsafe {
        SubclassingAdapter::new(
            Retained::as_ptr(&view).cast_mut().cast(),
            buttons.clone(),
            presses,
        )
    };
    let layer = CALayer::new();
    // The layer first: the view then only hosts it, and AppKit draws nothing of its own.
    let host = CALayer::new();
    host.addSublayer(&layer);
    view.setLayer(Some(&host));
    view.setWantsLayer(true);
    let owner: &AnyObject = &view;
    // SAFETY: the view is the owner of its own area, so it outlives it, and has the methods it calls.
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            nowhere,
            NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect,
            Some(owner),
            None,
        )
    };
    view.addTrackingArea(&area);
    panel.setContentView(Some(&view));
    (panel, layer, adapter)
}
