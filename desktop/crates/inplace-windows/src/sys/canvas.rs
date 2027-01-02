#![allow(
    unsafe_code,
    reason = "Direct2D is COM, and it paints on a bitmap of GDI"
)]

use std::mem::size_of;

use audie_inplace::PanelFrame;
use audie_inplace::color::Rgba;
use audie_inplace::layout::Shape;
use audie_inplace::space::{InPanel, Physical, Rect, Scale};
use windows::Win32::Foundation::{E_FAIL, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE, D2D1_TEXT_ANTIALIAS_MODE_ALIASED,
    D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory,
    ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLOR_HIGHLIGHT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetSysColor, HBITMAP, HDC, HGDIOBJ,
    SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FE_FONTSMOOTHINGCLEARTYPE, SPI_GETFONTSMOOTHING, SPI_GETFONTSMOOTHINGTYPE,
    SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{Error, Result};
use windows_numerics::Vector2;

use super::letters::{Letters, Line};
use crate::face::{Face, sizes};
use crate::sheet::{Extent, Fill, Sheet, best_fit, fill};

/// Paints frames on a bitmap in memory. It never touches the screen.
pub(crate) struct Canvas {
    target: ID2D1DCRenderTarget,
    letters: Letters,
    bitmap: Option<Bitmap>,
}

impl Canvas {
    pub(crate) fn new() -> Result<Self> {
        // SAFETY: the canvas stays on the thread that made it.
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            // What it paints is the size of a word: not worth a trip to the graphics card.
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            // One unit is one pixel. The scale is in the coordinates already.
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        Ok(Self {
            // SAFETY: the pointer is to a value of ours.
            target: unsafe { factory.CreateDCRenderTarget(&raw const properties) }?,
            letters: Letters::new()?,
            bitmap: None,
        })
    }

    /// The device with the frame painted on it, from its top left corner, `sheet` large.
    pub(crate) fn paint(
        &mut self,
        frame: &PanelFrame<Physical>,
        sheet: Sheet,
        gdi_text: bool,
    ) -> Result<HDC> {
        let bitmap = match self.bitmap.take() {
            Some(bitmap) if bitmap.size == (sheet.width, sheet.height) => bitmap,
            _ => Bitmap::new(sheet.width, sheet.height)?,
        };
        let device = self.bitmap.insert(bitmap).device;
        let whole = RECT {
            left: 0,
            top: 0,
            right: sheet.width,
            bottom: sheet.height,
        };
        // SAFETY: the bitmap of the device is one of 32 bits, which the target was made for.
        unsafe { self.target.BindDC(device, &raw const whole) }?;
        // SAFETY: it pairs with the `EndDraw` below, which always runs.
        unsafe { self.target.BeginDraw() };
        let drawn = self.draw(frame, sheet.origin(&frame.layout.frame), gdi_text);
        // SAFETY: it pairs with the `BeginDraw` above.
        let ended = unsafe { self.target.EndDraw(None, None) };
        drawn.and(ended).map(|()| device)
    }

    /// Gives the memory of the bitmap back.
    pub(crate) fn clear(&mut self) {
        self.bitmap = None;
    }

    #[cfg(test)]
    pub(crate) fn pixels(&self) -> Vec<[u8; 4]> {
        let bitmap = self.bitmap.as_ref();
        bitmap
            .map(|bitmap| bitmap.pixels().to_vec())
            .unwrap_or_default()
    }

    fn draw(&self, frame: &PanelFrame<Physical>, origin: (f64, f64), gdi_text: bool) -> Result<()> {
        // SAFETY: between `BeginDraw` and `EndDraw`, as every call that draws below. No color is
        // transparent.
        unsafe { self.target.Clear(None) };
        // Asked at each frame: the user may change it while a reading goes on.
        let selection = selection_color();
        for shape in &frame.layout.shapes {
            let line = self.landed(shape, frame.scale, gdi_text);
            let landed = shape
                .text
                .as_ref()
                .zip(line.as_ref().map(|line| line.extent));
            let fill = fill(shape, landed, selection);
            self.draw_fill(&fill, shape.radius, origin)?;
            if let (Some(line), Some(ink)) = (line, fill.ink) {
                let brush = self.brush(ink.color)?;
                let at = Vector2 {
                    X: (origin.0 + ink.x) as f32,
                    Y: (origin.1 + ink.y) as f32,
                };
                // SAFETY: a setter on an object that is alive.
                unsafe { self.target.SetTextAntialiasMode(smoothing()) };
                // SAFETY: the layout and the brush are alive.
                unsafe {
                    self.target.DrawTextLayout(
                        at,
                        &line.layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    )
                };
            }
        }
        Ok(())
    }

    /// The word of a shape set in its font, when it lands on the one of the app.
    fn landed(&self, shape: &Shape, scale: Scale, gdi_text: bool) -> Option<Line> {
        let text = shape.text.as_ref()?;
        let face = Face::from_name(&text.font.name)?;
        let mut lines: Vec<Line> = sizes(text.font.size, scale, gdi_text)
            .into_iter()
            .filter_map(|size| self.letters.set(text.text.expose(), &face, size, gdi_text))
            .collect();
        let extents: Vec<Extent> = lines.iter().map(|line| line.extent).collect();
        let best = best_fit(&extents, text.word, scale)?;
        Some(lines.swap_remove(best))
    }

    fn draw_fill(&self, fill: &Fill, radius: f64, origin: (f64, f64)) -> Result<()> {
        let brush = self.brush(fill.color)?;
        let shape = rounded(fill.frame, radius, origin);
        // SAFETY: the pointer is to a value of ours, and the brush is alive.
        unsafe { self.target.FillRoundedRectangle(&raw const shape, &brush) };
        let Some(outline) = fill.outline else {
            return Ok(());
        };
        // A line is drawn half to each side of its path. The inner ring is just inside of the edge
        // of the fill and the outer one just outside.
        for (color, out) in [
            (outline.inner, -outline.width / 2.0),
            (outline.outer, outline.width / 2.0),
        ] {
            let brush = self.brush(color)?;
            let ring = rounded(fill.frame.outset(out, out), radius + out, origin);
            // SAFETY: the pointer is to a value of ours, and the brush is alive.
            unsafe {
                self.target.DrawRoundedRectangle(
                    &raw const ring,
                    &brush,
                    outline.width as f32,
                    None,
                )
            };
        }
        Ok(())
    }

    fn brush(&self, color: Rgba) -> Result<ID2D1SolidColorBrush> {
        let color = D2D1_COLOR_F {
            r: color.r as f32,
            g: color.g as f32,
            b: color.b as f32,
            a: color.a as f32,
        };
        // SAFETY: the pointer is to a value of ours.
        unsafe { self.target.CreateSolidColorBrush(&raw const color, None) }
    }
}

fn rounded(frame: Rect<InPanel>, radius: f64, origin: (f64, f64)) -> D2D1_ROUNDED_RECT {
    let radius = radius.max(0.0) as f32;
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: (origin.0 + frame.x) as f32,
            top: (origin.1 + frame.y) as f32,
            right: (origin.0 + frame.max_x()) as f32,
            bottom: (origin.1 + frame.max_y()) as f32,
        },
        radiusX: radius,
        radiusY: radius,
    }
}

/// The color text is selected in. The text that is read stays selected, so it is what is under the
/// highlight.
fn selection_color() -> Rgba {
    // SAFETY: it takes the number of a color.
    let color = unsafe { GetSysColor(COLOR_HIGHLIGHT) };
    let [r, g, b, _] = color.to_le_bytes().map(|c| f64::from(c) / 255.0);
    Rgba { r, g, b, a: 1.0 }
}

/// How the user has the edges of letters smoothed, which is how the apps draw them.
fn smoothing() -> D2D1_TEXT_ANTIALIAS_MODE {
    if parameter(SPI_GETFONTSMOOTHING) == Some(0) {
        D2D1_TEXT_ANTIALIAS_MODE_ALIASED
    } else if parameter(SPI_GETFONTSMOOTHINGTYPE) == Some(FE_FONTSMOOTHINGCLEARTYPE) {
        D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE
    } else {
        D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE
    }
}

/// `which` has to be one whose value is a number of 32 bits.
fn parameter(which: SYSTEM_PARAMETERS_INFO_ACTION) -> Option<u32> {
    let mut value = 0u32;
    let no_change = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    // SAFETY: the pointer is to a number of ours, of the size of what is asked.
    unsafe { SystemParametersInfoW(which, 0, Some((&raw mut value).cast()), no_change) }.ok()?;
    Some(value)
}

/// A bitmap of 32 bits in a device of its own.
pub(super) struct Bitmap {
    device: HDC,
    bitmap: HBITMAP,
    /// What the device had when it was made, to be put back before it goes.
    before: HGDIOBJ,
    size: (i32, i32),
    bits: *const [u8; 4],
}

impl Bitmap {
    pub(super) fn new(width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(0),
                biWidth: width,
                // Negative: the first row is the top one.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: the pointers are to values of ours. The bitmap owns its memory.
        let bitmap = unsafe {
            CreateDIBSection(
                None,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                None,
                0,
            )
        }?;
        // SAFETY: no device means one like the screen.
        let device = unsafe { CreateCompatibleDC(None) };
        // SAFETY: the bitmap is new, and in no other device.
        let before = unsafe { SelectObject(device, bitmap.into()) };
        let made = Self {
            device,
            bitmap,
            before,
            size: (width, height),
            bits: bits.cast(),
        };
        if device.is_invalid() || before.is_invalid() {
            return Err(Error::new(E_FAIL, "no device to paint on"));
        }
        Ok(made)
    }

    /// Blue, green, red and alpha, from the top left.
    pub(super) fn pixels(&self) -> &[[u8; 4]] {
        // It fails only when a drawing before it did, which was already told.
        // SAFETY: it takes nothing. GDI may still be drawing.
        let _done = unsafe { GdiFlush() };
        let count = self.size.0 as usize * self.size.1 as usize;
        // SAFETY: the bitmap holds this many pixels and is alive, with nothing drawing on it.
        unsafe { std::slice::from_raw_parts(self.bits, count) }
    }

    pub(super) fn device(&self) -> HDC {
        self.device
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: the device is ours, and the bitmap has to be out of it to be deleted.
        unsafe { SelectObject(self.device, self.before) };
        // SAFETY: it is ours and in no device.
        let deleted = unsafe { DeleteObject(self.bitmap.into()) }.as_bool();
        // SAFETY: it is ours and not used anymore.
        let closed = unsafe { DeleteDC(self.device) }.as_bool();
        if !deleted || !closed {
            tracing::debug!("a bitmap of the highlight was not freed");
        }
    }
}
