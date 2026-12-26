//! The word of the strong marker, drawn into an image.
#![allow(
    unsafe_code,
    reason = "a bitmap is made from a pointer, and the attributes are untyped"
)]

use std::ptr;

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSGraphicsContext, NSStringDrawingOptions, NSStringNSExtendedStringDrawing};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::NSString;

use super::font;
use crate::marker::Word;

/// A transparent bitmap that counts in points from the bottom left, `scale` pixels to a point.
pub(crate) fn canvas(size: CGSize, scale: f64) -> Option<CFRetained<CGContext>> {
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let pixels = |points: f64| (points * scale).ceil() as usize;
    // SAFETY: with no buffer of ours the system makes one, of the size it works out itself.
    let context = unsafe {
        CGBitmapContextCreate(
            ptr::null_mut(),
            pixels(size.width),
            pixels(size.height),
            8,
            0,
            Some(&srgb),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }?;
    CGContext::scale_ctm(Some(&context), scale, scale);
    Some(context)
}

/// An image of `size` with the word starting at `from`, the left end of its baseline.
pub(super) fn image_of(
    word: &Word,
    from: CGPoint,
    size: CGSize,
    scale: f64,
) -> Option<CFRetained<CGImage>> {
    let context = canvas(size, scale)?;
    draw(&context, word, from);
    CGBitmapContextCreateImage(Some(&context))
}

/// Draws the word with the left end of its baseline at `from`.
pub(crate) fn draw(context: &CGContext, word: &Word, from: CGPoint) {
    let Some(font) = font::named(&word.font, word.size) else {
        return;
    };
    autoreleasepool(|_| {
        NSGraphicsContext::saveGraphicsState_class();
        let current = NSGraphicsContext::graphicsContextWithCGContext_flipped(context, false);
        NSGraphicsContext::setCurrentContext(Some(&current));
        // With no option for lines, the origin of the rectangle is the baseline of the one line. Its
        // size only cuts a text that does not fit, and this one was measured.
        let line = CGRect::new(from, CGSize::new(f64::from(u16::MAX), f64::from(u16::MAX)));
        // SAFETY: a font and a color, each under its key.
        unsafe {
            NSString::from_str(word.text.expose()).drawWithRect_options_attributes_context(
                line,
                NSStringDrawingOptions::empty(),
                Some(&font::attributes(&font, word.color)),
                None,
            );
        }
        NSGraphicsContext::restoreGraphicsState_class();
    });
}
