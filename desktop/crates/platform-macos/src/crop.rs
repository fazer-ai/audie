//! Leaves out the plain margins of a picture before its text is read.
//!
//! On macOS 15 and 26 Vision gets lost in a small table with a lot of empty space around it: it takes
//! the columns for upright lines of Chinese, or finds only one of them. With no margins it reads all
//! the cells.

use std::io::Cursor;

/// How much two neighbours differ for something to be there. Low, so that pale text stays.
const INK: u8 = 16;
/// What stays around the content.
const MARGIN: usize = 12;
/// Below this a letter may be as tall as the picture, and is not the side of a window.
const TALL: usize = 200;

/// A picture with no margins, and where it was in the whole one.
pub(crate) struct Cropped {
    pub(crate) png: Vec<u8>,
    pub(crate) left: usize,
    pub(crate) top: usize,
}

/// `None` when there is nothing to leave out, or when it cannot be read here: the whole one is used.
pub(crate) fn cropped(png: &[u8]) -> Option<Cropped> {
    let mut decoder = png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    let (width, height) = (info.width as usize, info.height as usize);
    let size = info.color_type.samples();
    let (columns, rows) = content(&pixels, width, height, info.line_size, size)?;
    if columns.len() == width && rows.len() == height {
        return None;
    }
    let mut kept = Vec::with_capacity(columns.len() * rows.len() * size);
    for row in rows.clone() {
        let at = row * info.line_size;
        kept.extend_from_slice(pixels.get(at + columns.start * size..at + columns.end * size)?);
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(
        &mut out,
        columns.len().try_into().ok()?,
        rows.len().try_into().ok()?,
    );
    encoder.set_color(info.color_type);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&kept))
        .ok()?;
    Some(Cropped {
        png: out,
        left: columns.start,
        top: rows.start,
    })
}

type Span = std::ops::Range<usize>;

/// The columns and the rows with something in them. The side of a window, a line as tall as the
/// picture, is not content.
fn content(
    pixels: &[u8],
    width: usize,
    height: usize,
    line: usize,
    size: usize,
) -> Option<(Span, Span)> {
    let changes = |row: usize| {
        let row = pixels.get(row * line..row * line + width * size);
        let row = row.unwrap_or_default();
        let after = row.chunks_exact(size).skip(1);
        row.chunks_exact(size)
            .zip(after)
            .enumerate()
            .filter(|(_, (a, b))| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > INK))
            .map(|(column, _)| column)
    };
    let mut columns = vec![0_usize; width];
    for row in 0..height {
        for column in changes(row) {
            if let Some(count) = columns.get_mut(column) {
                *count += 1;
            }
        }
    }
    let is_content = |column: usize| {
        let count = columns.get(column).copied().unwrap_or_default();
        count > 0 && (height < TALL || count < height * 8 / 10)
    };
    let mut has = (0..height).filter(|row| changes(*row).any(is_content));
    let top = has.next()?;
    let bottom = has.next_back().unwrap_or(top);
    let left = (0..width).find(|column| is_content(*column))?;
    let right = (0..width).rfind(|column| is_content(*column))?;
    let span = |from: usize, to: usize, end: usize| {
        from.saturating_sub(MARGIN)..(to + 2 + MARGIN).min(end)
    };
    Some((span(left, right, width), span(top, bottom, height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, ink: &[(usize, usize, u8)]) -> Vec<u8> {
        let mut pixels = vec![255_u8; width * height];
        for (x, y, value) in ink {
            pixels[y * width + x] = *value;
        }
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
        drop(writer);
        out
    }

    fn size(png: &[u8]) -> (u32, u32) {
        let reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        (reader.info().width, reader.info().height)
    }

    #[test]
    fn the_margins_are_left_out_and_the_place_is_told() {
        let ink = [(100, 80, 0), (200, 150, 0)];
        let cropped = cropped(&picture(600, 400, &ink)).unwrap();
        assert_eq!((cropped.left, cropped.top), (87, 68));
        assert_eq!(size(&cropped.png), (127, 96));
    }

    #[test]
    fn a_small_pale_mark_far_away_stays() {
        let ink = [(100, 80, 0), (580, 390, 230)];
        let cropped = cropped(&picture(600, 400, &ink)).unwrap();
        assert_eq!(size(&cropped.png), (507, 332));
    }

    #[test]
    fn the_side_of_a_window_is_not_content() {
        let mut ink: Vec<_> = (0..400).map(|y| (500, y, 90)).collect();
        ink.push((100, 80, 0));
        let cropped = cropped(&picture(600, 400, &ink)).unwrap();
        assert!(size(&cropped.png).0 < 40);
    }

    #[test]
    fn a_letter_as_tall_as_a_low_picture_stays() {
        let mut ink: Vec<_> = (0..30).map(|y| (500, y, 0)).collect();
        ink.push((100, 10, 0));
        let cropped = cropped(&picture(600, 30, &ink)).unwrap();
        assert_eq!(size(&cropped.png).0, 427);
    }

    #[test]
    fn a_plain_picture_and_one_that_is_not_a_png_stay_whole() {
        assert!(cropped(&picture(600, 400, &[])).is_none());
        assert!(cropped(b"no picture").is_none());
    }
}
