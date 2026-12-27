//! The window, made of the controls of AppKit, so it looks, reads and scales as the system does.
#![allow(
    unsafe_code,
    reason = "a selector, and the untyped attributes of a text"
)]

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibilityAnnouncementKey, NSAccessibilityAnnouncementRequestedNotification,
    NSAccessibilityPostNotificationWithUserInfo, NSApplication, NSBackingStoreType, NSButton,
    NSColor, NSFloatingWindowLevel, NSFont, NSFontAttributeName, NSForegroundColorAttributeName,
    NSImage, NSImageView, NSLayoutAttribute, NSPanel, NSScreen, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindowButton, NSWindowCollectionBehavior,
    NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSEdgeInsets, NSMutableAttributedString, NSPoint,
    NSRect, NSSize, NSString,
};

use crate::page::{Line, Page, Tone};
use crate::place::{self, Area};

const WIDTH: f64 = 320.0;
const MARGIN: f64 = 18.0;
const BADGE: f64 = 24.0;
const GAP: f64 = 10.0;
/// Room for the close button, which floats over the content.
const TOP: f64 = 34.0;

pub(super) struct Window {
    panel: Retained<NSPanel>,
}

impl Window {
    pub(super) fn new(main: MainThreadMarker) -> Self {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(main),
            NSRect::default(),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::FullSizeContentView
                // A click here leaves the settings in front.
                | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            true,
        );
        // SAFETY: the panel is kept by a reference of its own, which closing it must not take.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        panel.setTitlebarAppearsTransparent(true);
        for button in [
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(button) = panel.standardWindowButton(button) {
                button.setHidden(true);
            }
        }
        // The app is behind the settings the whole time.
        panel.setHidesOnDeactivate(false);
        panel.setLevel(NSFloatingWindowLevel);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        Self { panel }
    }

    pub(super) fn open(&self) {
        self.panel.orderFrontRegardless();
    }

    pub(super) fn is_open(&self) -> bool {
        self.panel.isVisible()
    }

    pub(super) fn follow(&self, settings: Area, main: MainThreadMarker) {
        let screen = NSScreen::screens(main)
            .iter()
            .map(|screen| area(screen.visibleFrame()))
            .max_by(|a, b| a.shared(settings).total_cmp(&b.shared(settings)));
        let Some(screen) = screen else { return };
        let frame = self.panel.frame();
        let (x, y) = place::beside(settings, (frame.size.width, frame.size.height), screen);
        if (x - frame.origin.x).abs() > 1.0 || (y - frame.origin.y).abs() > 1.0 {
            self.panel.setFrameOrigin(NSPoint::new(x, y));
        }
    }

    pub(super) fn draw(&self, page: &Page, words: &dyn Fn(Line) -> String, main: MainThreadMarker) {
        let title = words(page.title);
        self.panel.setTitle(&NSString::from_str(&title));
        let content = self.content(page, words, main);
        let top = self.panel.frame();
        let top = NSPoint::new(top.origin.x, top.origin.y + top.size.height);
        self.panel.setContentView(Some(&content));
        content.layoutSubtreeIfNeeded();
        self.panel
            .setContentSize(NSSize::new(WIDTH, content.fittingSize().height));
        self.panel.setFrameTopLeftPoint(top);
        let news = match page.note {
            Some((line, Tone::Warning | Tone::Done)) => Some(line),
            _ => page.steps.get(page.now).copied(),
        };
        if let Some(line) = news {
            announce(&words(line).replace("**", ""), main);
        }
    }

    fn content(
        &self,
        page: &Page,
        words: &dyn Fn(Line) -> String,
        main: MainThreadMarker,
    ) -> Retained<NSStackView> {
        let inside = WIDTH - 2.0 * MARGIN;
        let title = label(
            &words(page.title),
            &NSFont::boldSystemFontOfSize(15.0),
            &NSColor::labelColor(),
            inside,
            main,
        );
        let mut rows: Vec<Retained<NSView>> =
            vec![Retained::into_super(Retained::into_super(title))];
        for (index, line) in page.steps.iter().enumerate() {
            let color = if index == page.now {
                NSColor::labelColor()
            } else {
                NSColor::secondaryLabelColor()
            };
            let text = label(&words(*line), &font(), &color, inside - BADGE - GAP, main);
            let views: [Retained<NSView>; 2] = [
                Retained::into_super(Retained::into_super(badge(index, page.now, main))),
                Retained::into_super(Retained::into_super(text)),
            ];
            rows.push(Retained::into_super(row(&views, main)));
        }
        if let Some((line, tone)) = page.note {
            let color = match tone {
                Tone::Plain => NSColor::secondaryLabelColor(),
                Tone::Warning => NSColor::systemOrangeColor(),
                Tone::Done => NSColor::systemGreenColor(),
            };
            let note = label(&words(line), &font(), &color, inside, main);
            rows.push(Retained::into_super(Retained::into_super(note)));
        }
        let target: &AnyObject = &self.panel;
        // SAFETY: the panel has this method, and outlives its own content.
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(&words(page.button)),
                Some(target),
                Some(sel!(performClose:)),
                main,
            )
        };
        rows.push(Retained::into_super(Retained::into_super(button)));

        let content = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&rows), main);
        content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        content.setAlignment(NSLayoutAttribute::Leading);
        content.setSpacing(14.0);
        content.setEdgeInsets(NSEdgeInsets {
            top: TOP,
            left: MARGIN,
            bottom: MARGIN,
            right: MARGIN,
        });
        content
    }

    pub(super) fn close(&self) {
        self.panel.orderOut(None);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.close();
    }
}

fn font() -> Retained<NSFont> {
    NSFont::systemFontOfSize(13.0)
}

fn row(views: &[Retained<NSView>], main: MainThreadMarker) -> Retained<NSStackView> {
    let row = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(views), main);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setAlignment(NSLayoutAttribute::CenterY);
    row.setSpacing(GAP);
    row
}

/// The number of the step, or a check once it is behind.
fn badge(index: usize, now: usize, main: MainThreadMarker) -> Retained<NSImageView> {
    let (symbol, color) = if index < now {
        (
            "checkmark.circle.fill".to_owned(),
            NSColor::systemGreenColor(),
        )
    } else if index == now {
        (
            format!("{}.circle.fill", index + 1),
            NSColor::controlAccentColor(),
        )
    } else {
        (
            format!("{}.circle", index + 1),
            NSColor::tertiaryLabelColor(),
        )
    };
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(&symbol),
        None,
    );
    let view = match image {
        Some(image) => NSImageView::imageViewWithImage(&image, main),
        None => NSImageView::new(main),
    };
    view.setSymbolConfiguration(Some(
        &objc2_app_kit::NSImageSymbolConfiguration::configurationWithPointSize_weight(
            20.0, // NSFontWeightMedium.
            0.23,
        ),
    ));
    view.setContentTintColor(Some(&color));
    for anchor in [view.widthAnchor(), view.heightAnchor()] {
        anchor.constraintEqualToConstant(BADGE).setActive(true);
    }
    view
}

/// `**` around what is on the screen of the settings, which goes in bold.
fn label(
    text: &str,
    font: &NSFont,
    color: &NSColor,
    width: f64,
    main: MainThreadMarker,
) -> Retained<NSTextField> {
    let all = NSMutableAttributedString::new();
    let bold = NSFont::boldSystemFontOfSize(font.pointSize());
    for (index, part) in text.split("**").enumerate() {
        let font = if index % 2 == 1 { &bold } else { font };
        // SAFETY: constants of the framework, set before any code of ours runs.
        let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
        let attributes = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &[font, color]);
        // SAFETY: each attribute has the type its key asks for.
        let part = unsafe {
            NSAttributedString::new_with_attributes(&NSString::from_str(part), &attributes)
        };
        all.appendAttributedString(&part);
    }
    let label = NSTextField::wrappingLabelWithString(&NSString::new(), main);
    label.setSelectable(false);
    label.setAttributedStringValue(&all);
    label.setPreferredMaxLayoutWidth(width);
    label
}

/// For who hears the screen.
fn announce(text: &str, main: MainThreadMarker) {
    let app = NSApplication::sharedApplication(main);
    let text = NSString::from_str(text);
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let key = unsafe { NSAccessibilityAnnouncementKey };
    let info = NSDictionary::<NSString, AnyObject>::from_slices(&[key], &[&*text]);
    // SAFETY: the same.
    let news = unsafe { NSAccessibilityAnnouncementRequestedNotification };
    // SAFETY: the app is an element, and the key of an announcement takes a string.
    unsafe { NSAccessibilityPostNotificationWithUserInfo(&app, news, Some(&info)) };
}

fn area(rect: NSRect) -> Area {
    Area {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}
