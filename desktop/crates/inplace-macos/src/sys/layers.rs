//! The marks as Core Animation layers.
#![allow(unsafe_code, reason = "what a layer shows is untyped")]

use audie_inplace::color::Rgba;
use audie_inplace::space::{InPanel, Rect};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_quartz_core::CALayer;

use super::word_image;
use crate::marker::{Mark, Word};

/// The layers of the marks, back to front, for a panel `height` points high on a screen with
/// `scale` pixels to a point.
pub(crate) fn layers(marks: &[Mark], height: f64, scale: f64) -> Vec<Retained<CALayer>> {
    let mut layers = Vec::new();
    for mark in marks {
        let frame = upwards(mark.frame, height);
        let fill = CALayer::new();
        fill.setFrame(frame);
        fill.setCornerRadius(mark.radius);
        fill.setBackgroundColor(Some(&color(mark.fill)));
        // The border of a layer is inside its edge, so the outer ring is a layer around it.
        let ring = mark.outline.map(|outline| {
            fill.setBorderWidth(outline.width);
            fill.setBorderColor(Some(&color(outline.inner)));
            let ring = CALayer::new();
            ring.setFrame(upwards(
                mark.frame.outset(outline.width, outline.width),
                height,
            ));
            ring.setCornerRadius(mark.radius + outline.width);
            ring.setBorderWidth(outline.width);
            ring.setBorderColor(Some(&color(outline.outer)));
            ring
        });
        layers.push(fill);
        layers.extend(ring);
        layers.extend(
            mark.word
                .as_ref()
                .and_then(|word| word_layer(word, frame, scale)),
        );
    }
    layers
}

/// The word over its mark. The image covers whole pixels of the screen: one that did not would be
/// drawn between them, blurred.
fn word_layer(word: &Word, mark: CGRect, scale: f64) -> Option<Retained<CALayer>> {
    let down = |at: f64| (at * scale).floor() / scale;
    let up = |at: f64| (at * scale).ceil() / scale;
    let origin = CGPoint::new(down(mark.origin.x), down(mark.origin.y));
    let size = CGSize::new(
        up(mark.origin.x + mark.size.width) - origin.x,
        up(mark.origin.y + mark.size.height) - origin.y,
    );
    let from = CGPoint::new(
        mark.origin.x - origin.x,
        mark.origin.y - origin.y + word.baseline,
    );
    let image = word_image::image_of(word, from, size, scale)?;
    let layer = CALayer::new();
    layer.setFrame(CGRect::new(origin, size));
    layer.setContentsScale(scale);
    let image: &AnyObject = image.as_ref();
    // SAFETY: a layer shows an image.
    unsafe { layer.setContents(Some(image)) };
    Some(layer)
}

/// Core Animation counts from the bottom on the Mac.
fn upwards(rect: Rect<InPanel>, height: f64) -> CGRect {
    CGRect::new(
        CGPoint::new(rect.x, height - rect.max_y()),
        CGSize::new(rect.w, rect.h),
    )
}

fn color(color: Rgba) -> CFRetained<CGColor> {
    CGColor::new_srgb(color.r, color.g, color.b, color.a)
}
