//! The native panel that draws the highlight over the source app.
//!
//! A borderless `NSPanel` that never activates and lets every click through,
//! sized to the shapes it draws (one `NSBox` each) and ordered right above
//! the source window at the normal level. Windows over the source window
//! then cover the highlight too, which a floating level would not do. It
//! joins every Space and full screen apps, since the source may be in one.
//!
//! The strong marker is an opaque fill with the word drawn again on it,
//! in the app's font, at the app's place: the text being read stays
//! selected, and a translucent fill over the selection only muddies it.
//! When the app gives no font, or the word set in it would not land on the
//! original ([`font_fit`]), the fill stays translucent over the app's own
//! text instead.
//!
//! Touched only on the main thread: the worker sends each frame with
//! `run_on_main_thread`.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSColor, NSColorSpace, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSNormalWindowLevel, NSPanel, NSScreen, NSStringDrawing,
    NSStringDrawingOptions, NSStringNSExtendedStringDrawing, NSTitlePosition, NSView,
    NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSAttributedStringKey, NSDictionary, NSPoint, NSRect, NSSize, NSString};

use super::super::geometry::{
    baseline, font_fit, ink_box, needs_outline, panel_host, solid_needs_outline, system_weight,
    Layout, Rect, Rgba, ShapeText,
};

/// A word set in a font, ready to draw: the string, its attributes and
/// where its baseline sits in the view.
struct Ink {
    text: Retained<NSString>,
    attributes: Retained<NSDictionary<NSAttributedStringKey, AnyObject>>,
    /// The baseline, in the view, which covers the text alone.
    baseline: f64,
    /// The text's own box in the panel ([`ink_box`]).
    frame: Rect,
}

define_class!(
    /// The word drawn again on the strong marker.
    // SAFETY: NSView has no subclassing requirements beyond the main
    // thread, and this class does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "FazerAiReaderMarkerText"]
    #[ivars = RefCell<Option<Ink>>]
    struct MarkerText;

    impl MarkerText {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let ink = self.ivars().borrow();
            let Some(ink) = ink.as_ref() else {
                return;
            };
            let size = self.frame().size;
            // Without `UsesLineFragmentOrigin` the rectangle's origin is
            // the baseline of the one line.
            let at = NSRect::new(NSPoint::new(0.0, ink.baseline), size);
            // SAFETY: the attributes are a font and a color under their
            // AppKit keys.
            unsafe {
                ink.text.drawWithRect_options_attributes_context(
                    at,
                    NSStringDrawingOptions::empty(),
                    Some(&ink.attributes),
                    None,
                );
            }
        }
    }
);

impl MarkerText {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(None));
        let frame = ns_rect(Rect::new(0.0, 0.0, 1.0, 1.0));
        // SAFETY: NSView's designated initializer, on a fresh object.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
}

/// The font of a word, from its PostScript name, or `None` when AppKit
/// would give another one. A page set in the system font reports a
/// private name (`.SFNS-Regular`) for which `fontWithName` returns Times
/// New Roman, so it is rebuilt from the system font at its weight. Any
/// other name must come back as itself, not as a substitute.
pub(super) fn ns_font(name: &str, size: f64) -> Option<Retained<NSFont>> {
    if name.starts_with('.') {
        return system_weight(name).map(|weight| NSFont::systemFontOfSize_weight(size, weight));
    }
    NSFont::fontWithName_size(&NSString::from_str(name), size)
        .filter(|font| font.fontName().to_string().eq_ignore_ascii_case(name))
}

fn attributes(
    font: &NSFont,
    color: &NSColor,
) -> Retained<NSDictionary<NSAttributedStringKey, AnyObject>> {
    // SAFETY: AppKit's attribute keys, statics that live for the process.
    let keys: [&NSAttributedStringKey; 2] =
        unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [font.as_ref(), color.as_ref()];
    NSDictionary::from_slices(&keys, &values)
}

/// The word set in the app's font, or why it would not land on the
/// original (the sizes, for the log).
fn ink_for(text: &ShapeText) -> Result<Ink, String> {
    let font = ns_font(&text.font.name, text.font.size)
        .ok_or_else(|| format!("no font {:?}", text.font.name))?;
    let string = NSString::from_str(&text.text);
    let color = ns_color(text.ink);
    // SAFETY: the attributes are a font and a color under their keys.
    let natural = unsafe { string.sizeWithAttributes(Some(&attributes(&font, &color))) }.width;
    let line_height = font.ascender() - font.descender() + font.leading();
    // Never the word itself in the log: it is the user's text.
    if !font_fit(natural, line_height, text.word) {
        return Err(format!(
            "{} {} sets the word {natural:.1} by {line_height:.1}, the app's is {:.1} by {:.1}",
            text.font.name, text.font.size, text.word.w, text.word.h
        ));
    }
    let baseline = text
        .font
        .baseline
        .unwrap_or_else(|| baseline(text.word.h, font.ascender(), -font.descender()));
    Ok(Ink {
        attributes: attributes(&font, &color),
        text: string,
        frame: ink_box(text.word, natural),
        baseline,
    })
}

struct Painter {
    panel: Retained<NSPanel>,
    content: Retained<NSView>,
    boxes: Vec<Retained<NSBox>>,
    /// The outer ring of each box's outline, when it has one.
    rings: Vec<Retained<NSBox>>,
    /// The word drawn again on each box, for the strong marker.
    texts: Vec<Retained<MarkerText>>,
    /// The word last set and whether it landed, to log each word once.
    last_ink: Option<(ShapeText, bool)>,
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
            texts: Vec::new(),
            last_ink: None,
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
            let text = MarkerText::new(mtm);
            text.setHidden(true);
            self.content.addSubview(&text);
            self.texts.push(text);
        }
        let screens: Vec<Rect> = NSScreen::screens(mtm)
            .iter()
            .map(|screen| {
                let f = screen.frame();
                Rect::new(f.origin.x, f.origin.y, f.size.width, f.size.height)
            })
            .collect();
        // The frame the panel has now, read back rather than remembered: a
        // display change moves a window on its own. A hidden panel starts
        // over from the screens.
        let current = self.panel.isVisible().then(|| {
            let f = self.panel.frame();
            Rect::new(f.origin.x, f.origin.y, f.size.width, f.size.height)
        });
        let host = panel_host(layout.frame, current, &screens);
        // The layout's shapes sit in its own frame; the panel's is larger.
        let (dx, dy) = (layout.frame.x - host.x, layout.frame.y - host.y);
        let place = |r: Rect| ns_rect(Rect::new(r.x + dx, r.y + dy, r.w, r.h));
        // Read at every frame: the user may change the accent color, or the
        // appearance, while a read goes on.
        let selection = selection_color();
        for (i, ((shape, ring), text)) in self
            .boxes
            .iter()
            .zip(&self.rings)
            .zip(&self.texts)
            .enumerate()
        {
            match layout.shapes.get(i) {
                Some(s) => {
                    let ink = s.text.as_ref().map(|t| (t, ink_for(t)));
                    if let Some((t, result)) = &ink {
                        let landed = result.is_ok();
                        if self.last_ink.as_ref() != Some(&((*t).clone(), landed)) {
                            match result {
                                Ok(_) => log::debug!("In-place marker: the word redrawn"),
                                Err(why) => log::debug!("In-place marker: translucent, {why}"),
                            }
                            self.last_ink = Some(((*t).clone(), landed));
                        }
                    }
                    let strong = ink.and_then(|(t, r)| r.ok().map(|ink| (t, ink)));
                    let fill = strong.as_ref().map_or(s.color, |(t, _)| t.solid);
                    // The opaque marker covers the word's own rectangle and
                    // no more: padded, it would hide the punctuation and the
                    // descenders next to the word.
                    let frame = strong.as_ref().map_or(s.frame, |(_, ink)| ink.frame);
                    shape.setFrame(place(frame));
                    shape.setCornerRadius(s.radius);
                    shape.setFillColor(&ns_color(fill));
                    let outline = s.outline.filter(|_| {
                        selection.is_some_and(|sel| match strong {
                            Some(_) => solid_needs_outline(fill, sel),
                            None => needs_outline(fill, sel),
                        })
                    });
                    match strong {
                        Some((_, ink)) => {
                            text.setFrame(place(ink.frame));
                            *text.ivars().borrow_mut() = Some(ink);
                            text.setNeedsDisplay(true);
                            text.setHidden(false);
                        }
                        None => {
                            *text.ivars().borrow_mut() = None;
                            text.setHidden(true);
                        }
                    }
                    match outline {
                        Some(o) => {
                            shape.setBorderWidth(o.width);
                            shape.setBorderColor(&ns_color(o.inner));
                            ring.setFrame(place(frame.outset(o.width, o.width)));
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
                    text.setHidden(true);
                }
            }
        }
        if current != Some(host) {
            self.panel.setFrame_display(ns_rect(host), true);
        }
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
