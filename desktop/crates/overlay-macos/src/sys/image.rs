//! A picture as Core Animation takes it.
#![allow(unsafe_code, reason = "making an image and reading a constant")]

use std::ptr;

use audie_overlay::Picture;
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    kCGColorSpaceSRGB,
};

/// `None` when the picture has fewer pixels than its size says.
pub(super) fn image(picture: &Picture) -> Option<CFRetained<CGImage>> {
    let (width, height) = (picture.width as usize, picture.height as usize);
    if picture.pixels.len() < width * height * 4 {
        return None;
    }
    let data = CFData::from_bytes(&picture.pixels);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    // SAFETY: a constant of the framework, never written.
    let name = unsafe { kCGColorSpaceSRGB };
    let space = CGColorSpace::with_name(Some(name))?;
    // SAFETY: the provider has every row of the size given, checked above, and no decoding table is
    // what a null one means.
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            width * 4,
            Some(&space),
            CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0),
            Some(&provider),
            ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

#[cfg(test)]
mod tests {
    use objc2_core_foundation::{CFType, CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{CGBitmapContextCreate, CGContext};
    use objc2_quartz_core::CALayer;

    use super::*;

    /// Draws a layer aside, without a window, and gives the rows from the top.
    fn drawn(layer: &CALayer, width: usize, height: usize) -> Vec<u8> {
        let mut pixels = vec![0_u8; width * height * 4];
        // SAFETY: a constant of the framework, never written.
        let name = unsafe { kCGColorSpaceSRGB };
        let space = CGColorSpace::with_name(Some(name));
        // SAFETY: the buffer has the rows of the size given and outlives the context.
        let context = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                width,
                height,
                8,
                width * 4,
                space.as_deref(),
                CGImageAlphaInfo::PremultipliedLast.0,
            )
        };
        let context: CFRetained<CGContext> = context.unwrap();
        layer.renderInContext(&context);
        drop(context);
        pixels
    }

    #[test]
    fn a_layer_shows_the_picture_the_right_way_up_and_in_its_colors() {
        let rows: [[u8; 4]; 6] = [
            [255, 0, 0, 255],
            [94, 106, 210, 255],
            [0, 0, 0, 0],
            [0, 0, 0, 87],
            [247, 247, 245, 255],
            [60, 60, 60, 120],
        ];
        let picture = Picture {
            width: 2,
            height: 3,
            pixels: rows.concat(),
        };
        let image = image(&picture).unwrap();
        let image: &CFType = &image;
        let layer = CALayer::new();
        layer.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(2.0, 3.0)));
        // SAFETY: an image is one of the types a layer takes.
        unsafe { layer.setContents(Some(image.as_ref())) };
        assert_eq!(drawn(&layer, 2, 3), picture.pixels);
    }

    #[test]
    fn a_picture_with_pixels_missing_is_refused() {
        let picture = Picture {
            width: 2,
            height: 2,
            pixels: vec![0; 15],
        };
        assert!(image(&picture).is_none());
    }
}
