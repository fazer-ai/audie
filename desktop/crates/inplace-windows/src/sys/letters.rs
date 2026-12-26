#![allow(unsafe_code, reason = "DirectWrite is COM")]

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE,
    DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteFont,
    IDWriteTextLayout,
};
use windows::core::{BOOL, HSTRING, Result, w};

use crate::face::Face;
use crate::sheet::Extent;

/// Wide and tall enough for any word: it never wraps, and is only measured.
const ROOM: f32 = 10_000.0;

/// A word set in a font, ready to draw.
pub(crate) struct Line {
    pub layout: IDWriteTextLayout,
    pub extent: Extent,
}

/// The fonts of the system, and text set in them.
pub(crate) struct Letters(IDWriteFactory);

impl Letters {
    pub(crate) fn new() -> Result<Self> {
        // SAFETY: the shared factory implements the interface asked for.
        Ok(Self(unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
        }?))
    }

    /// The font, only when the system has the family: it would answer with another one, which is
    /// not what the app shows (a page brings fonts of its own).
    fn font(&self, face: &Face) -> Option<IDWriteFont> {
        let mut fonts = None;
        // SAFETY: the pointer is to a place of ours for the collection.
        unsafe { self.0.GetSystemFontCollection(&raw mut fonts, false) }.ok()?;
        let fonts = fonts?;
        let (mut at, mut exists) = (0, BOOL::from(false));
        // SAFETY: the pointers are to values of ours, and the name lives through the call.
        unsafe {
            fonts.FindFamilyName(
                &HSTRING::from(face.family.as_str()),
                &raw mut at,
                &raw mut exists,
            )
        }
        .ok()?;
        if !exists.as_bool() {
            return None;
        }
        // SAFETY: the family was found at this place.
        let family = unsafe { fonts.GetFontFamily(at) }.ok()?;
        let weight = DWRITE_FONT_WEIGHT(face.weight);
        // SAFETY: a query on an object that is alive.
        unsafe { family.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, style(face)) }.ok()
    }

    /// The height GDI gives a line in this font.
    pub(crate) fn line_height(&self, face: &Face, size: f64) -> Option<f64> {
        let font = self.font(face)?;
        let mut metrics = DWRITE_FONT_METRICS::default();
        // SAFETY: the pointer is to a value of ours.
        unsafe { font.GetMetrics(&raw mut metrics) };
        let pixels = |units: u16| {
            (f64::from(units) * size / f64::from(metrics.designUnitsPerEm.max(1))).round()
        };
        Some(pixels(metrics.ascent) + pixels(metrics.descent))
    }

    /// `text` in a font `size` pixels high. `None` when the system does not have it. `gdi_text` puts
    /// the letters where GDI does, on whole pixels.
    pub(crate) fn set(&self, text: &str, face: &Face, size: f64, gdi_text: bool) -> Option<Line> {
        self.font(face)?;
        self.lay_out(text, face, size as f32, gdi_text).ok()
    }

    fn lay_out(&self, text: &str, face: &Face, size: f32, gdi_text: bool) -> Result<Line> {
        // SAFETY: the strings live through the call, and no collection means the system's.
        let format = unsafe {
            self.0.CreateTextFormat(
                &HSTRING::from(face.family.as_str()),
                None,
                DWRITE_FONT_WEIGHT(face.weight),
                style(face),
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )
        }?;
        // SAFETY: a setter on an object that is alive.
        unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP) }?;
        let text: Vec<u16> = text.encode_utf16().collect();
        let layout = if gdi_text {
            // SAFETY: the text lives through the call, and no transform means none.
            unsafe {
                self.0
                    .CreateGdiCompatibleTextLayout(&text, &format, ROOM, ROOM, 1.0, None, false)
            }
        } else {
            // SAFETY: the text lives through the call.
            unsafe { self.0.CreateTextLayout(&text, &format, ROOM, ROOM) }
        }?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: the pointer is to a value of ours.
        unsafe { layout.GetMetrics(&raw mut metrics) }?;
        Ok(Line {
            layout,
            extent: Extent {
                width: f64::from(metrics.width),
                height: f64::from(metrics.height),
            },
        })
    }
}

fn style(face: &Face) -> DWRITE_FONT_STYLE {
    if face.italic {
        DWRITE_FONT_STYLE_ITALIC
    } else {
        DWRITE_FONT_STYLE_NORMAL
    }
}
