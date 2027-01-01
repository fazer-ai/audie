//! The picture of the screen, from the file GNOME leaves to memory.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::{fmt, fs};

use audie_platform::area::Area;

/// Three bytes for each point: red, green and blue.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub points: Vec<u8>,
}

/// What was on the screen of the person is not for a log.
impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Picture({} by {})", self.width, self.height)
    }
}

impl Picture {
    /// `None` when the area is not inside.
    pub(crate) fn cut(&self, area: Area) -> Option<Self> {
        let sides = [area.left, area.top, area.width, area.height];
        let [left, top, width, height] = sides.map(|side| usize::try_from(side).ok());
        let (left, top, width, height) = (left?, top?, width?, height?);
        if left + width > self.width || top + height > self.height {
            return None;
        }
        let rows = self.points.chunks_exact(self.width * 3);
        let points = rows
            .skip(top)
            .take(height)
            .filter_map(|row| row.get(left * 3..(left + width) * 3))
            .flatten()
            .copied()
            .collect();
        Some(Self {
            width,
            height,
            points,
        })
    }
}

/// Reads the picture in `file` and deletes the file, which goes even when it is no picture.
pub(crate) fn take(file: &Path) -> io::Result<Picture> {
    let picture = open(file);
    if let Err(error) = fs::remove_file(file) {
        tracing::error!(%error, "the picture of the screen stayed on the disk");
    }
    picture
}

fn open(file: &Path) -> io::Result<Picture> {
    let mut decoder = png::Decoder::new(BufReader::new(File::open(file)?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let size = reader.output_buffer_size();
    let mut bytes = vec![0; size.ok_or_else(|| io::Error::other("a picture too large"))?];
    let info = reader.next_frame(&mut bytes)?;
    let samples = info.color_type.samples();
    if samples < 3 {
        return Err(io::Error::other("a picture with no colors"));
    }
    bytes.truncate(info.buffer_size());
    let points = bytes
        .chunks_exact(samples)
        .filter_map(|point| point.get(..3))
        .flatten()
        .copied()
        .collect();
    Ok(Picture {
        width: info.width as usize,
        height: info.height as usize,
        points,
    })
}

/// The file a `file:` address of this computer is about. The name of the folder is in the language
/// of the person, and the letters out of ASCII come as numbers.
pub(crate) fn file_of(address: &str) -> Option<PathBuf> {
    let path = address.strip_prefix("file://")?;
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(if byte == b'%' {
            let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
            let number = digit(rest.next())? * 16 + digit(rest.next())?;
            u8::try_from(number).ok()?
        } else {
            byte
        });
    }
    String::from_utf8(bytes)
        .ok()
        .map(OsString::from)
        .map(PathBuf::from)
}
