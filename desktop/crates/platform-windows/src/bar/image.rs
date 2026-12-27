//! The picture in the form Windows takes.

use audie_overlay::Picture;

/// Ready to be copied to a bitmap of the screen.
pub(crate) struct Image {
    pub width: i32,
    pub height: i32,
    /// Rows from the top, each pixel as `0xAARRGGBB`.
    pub pixels: Vec<u32>,
}

impl Image {
    /// `None` for an empty picture, or one whose size is not that of its pixels.
    pub(crate) fn new(picture: &Picture) -> Option<Self> {
        let width = i32::try_from(picture.width).ok()?;
        let height = i32::try_from(picture.height).ok()?;
        let (pixels, rest) = picture.pixels.as_chunks::<4>();
        let expected = usize::try_from(width.checked_mul(height)?).ok()?;
        if expected == 0 || pixels.len() != expected || !rest.is_empty() {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels: pixels
                .iter()
                .map(|&[red, green, blue, alpha]| u32::from_be_bytes([alpha, red, green, blue]))
                .collect(),
        })
    }
}
