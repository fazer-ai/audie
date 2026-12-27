//! The picture in the form X11 takes, and the part of it that takes clicks.

use audie_overlay::Picture;

/// A run of rows with the same pixels to click on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Strip {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

/// Ready to be sent to the server.
pub(crate) struct Image {
    pub width: u16,
    pub height: u16,
    /// Rows from the top, each pixel as the bytes blue, green, red and alpha.
    pub pixels: Vec<u8>,
    /// Where the picture is not fully transparent. A click elsewhere goes to the app below.
    pub solid: Vec<Strip>,
}

impl Image {
    /// `None` for an empty picture, or one whose size is not that of its pixels.
    pub(crate) fn new(picture: &Picture) -> Option<Self> {
        // The server counts places in 16 bits with a sign.
        let side = |length: u32| i16::try_from(length).ok()?.try_into().ok();
        let (width, height): (u16, u16) = (side(picture.width)?, side(picture.height)?);
        let (pixels, rest) = picture.pixels.as_chunks::<4>();
        let expected = usize::from(width) * usize::from(height);
        if expected == 0 || pixels.len() != expected || !rest.is_empty() {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels: pixels
                .iter()
                .flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha])
                .collect(),
            solid: strips(pixels, usize::from(width)),
        })
    }
}

/// Rows that are alike go together: a rounded bar has a few dozen strips instead of thousands.
fn strips(pixels: &[[u8; 4]], width: usize) -> Vec<Strip> {
    let mut strips: Vec<Strip> = Vec::new();
    let mut above = 0..0;
    for (y, row) in pixels.chunks_exact(width).enumerate() {
        let runs = runs(row);
        let is_same = runs.len() == above.len()
            && strips[above.clone()]
                .iter()
                .zip(&runs)
                .all(|(strip, run)| (strip.x, strip.width) == *run);
        if is_same {
            for strip in &mut strips[above.clone()] {
                strip.height += 1;
            }
        } else {
            above = strips.len()..strips.len() + runs.len();
            strips.extend(runs.into_iter().map(|(x, width)| Strip {
                x,
                y: y.try_into().unwrap_or(i16::MAX),
                width,
                height: 1,
            }));
        }
    }
    strips
}

/// Where a row is not transparent: the start and the length of each part.
fn runs(row: &[[u8; 4]]) -> Vec<(i16, u16)> {
    let mut runs: Vec<(i16, u16)> = Vec::new();
    let mut x: i16 = 0;
    for part in row.chunk_by(|a, b| (a[3] == 0) == (b[3] == 0)) {
        let length = u16::try_from(part.len()).unwrap_or(u16::MAX);
        if part.first().is_some_and(|pixel| pixel[3] != 0) {
            runs.push((x, length));
        }
        x = x.saturating_add_unsigned(length);
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of text for each row of the picture, with a dot where it is transparent.
    fn picture(rows: &[&str]) -> Picture {
        let pixels = rows.iter().flat_map(|row| row.bytes());
        Picture {
            width: rows[0].len().try_into().unwrap(),
            height: rows.len().try_into().unwrap(),
            pixels: pixels
                .flat_map(|byte| match byte {
                    b'.' => [0; 4],
                    _ => [10, 20, 30, 40],
                })
                .collect(),
        }
    }

    #[test]
    fn only_what_shows_takes_clicks() {
        let image = Image::new(&picture(&[".##.", "####", "####", "#..#"])).unwrap();
        let strip = |x, y, width, height| Strip {
            x,
            y,
            width,
            height,
        };
        assert_eq!(
            image.solid,
            [
                strip(1, 0, 2, 1),
                strip(0, 1, 4, 2),
                strip(0, 3, 1, 1),
                strip(3, 3, 1, 1),
            ]
        );
    }

    #[test]
    fn an_empty_row_between_two_alike_keeps_them_apart() {
        let image = Image::new(&picture(&["##", "..", "##"])).unwrap();
        let rows: Vec<(i16, u16)> = image.solid.iter().map(|s| (s.y, s.height)).collect();
        assert_eq!(rows, [(0, 1), (2, 1)]);
    }

    #[test]
    fn the_colors_are_in_the_order_of_x11() {
        let image = Image::new(&picture(&["#"])).unwrap();
        assert_eq!(image.pixels, [30, 20, 10, 40]);
    }

    #[test]
    fn a_picture_with_no_size_or_of_another_size_is_refused() {
        let mut wrong = picture(&["##"]);
        wrong.width = 3;
        let mut empty = picture(&["#"]);
        (empty.width, empty.pixels) = (0, Vec::new());
        let mut huge = picture(&["#"]);
        huge.width = 40_000;
        for picture in [wrong, empty, huge] {
            assert!(Image::new(&picture).is_none(), "{picture:?}");
        }
    }
}
