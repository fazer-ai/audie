//! The bitmap of the bar, and the call that puts it on the screen.
#![allow(unsafe_code, reason = "calls to GDI")]

use std::ffi::c_void;

use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, GdiFlush, HBITMAP, HDC,
    HGDIOBJ, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{Error, Owned, Result as Returned};

use crate::bar::image::Image;

/// A bitmap in memory, of one size, with the context it is drawn from.
pub(super) struct Surface {
    context: Context,
    /// Selected in the context, which goes first when this is dropped.
    _bitmap: Owned<HBITMAP>,
    pixels: *mut u32,
    size: (i32, i32),
}

impl Surface {
    pub(super) fn new(size: (i32, i32)) -> Returned<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                // Rows from the top.
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let context = Context::new()?;
        let mut pixels: *mut c_void = std::ptr::null_mut();
        // SAFETY: the description is complete, and `pixels` outlives the call.
        let bitmap = unsafe {
            CreateDIBSection(
                Some(context.0),
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut pixels,
                None,
                0,
            )
        }?;
        // SAFETY: it was made here and nobody else frees it.
        let bitmap = unsafe { Owned::new(bitmap) };
        // SAFETY: both were made here, and the bitmap lives as long as the context.
        unsafe { SelectObject(context.0, HGDIOBJ(bitmap.0)) };
        Ok(Self {
            context,
            _bitmap: bitmap,
            pixels: pixels.cast(),
            size,
        })
    }

    pub(super) fn fits(&self, image: &Image) -> bool {
        self.size == (image.width, image.height)
    }

    /// Changes what `window` shows, its size and its place, all at once.
    pub(super) fn put(&mut self, image: &Image, window: HWND, corner: (i32, i32)) -> Returned<()> {
        debug_assert!(self.fits(image));
        // SAFETY: it takes nothing. GDI may still be using the bitmap from the last time.
        unsafe { GdiFlush() }.ok()?;
        // SAFETY: the bitmap has four bytes for each pixel of this size, which is the one of the
        // image, and only this thread uses it.
        unsafe {
            std::ptr::copy_nonoverlapping(image.pixels.as_ptr(), self.pixels, image.pixels.len());
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: u8::MAX,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let place = POINT {
            x: corner.0,
            y: corner.1,
        };
        let size = SIZE {
            cx: self.size.0,
            cy: self.size.1,
        };
        let start = POINT::default();
        // SAFETY: the window and the context are of this thread, and the structs outlive the call.
        unsafe {
            UpdateLayeredWindow(
                window,
                None,
                Some(&raw const place),
                Some(&raw const size),
                Some(self.context.0),
                Some(&raw const start),
                COLORREF::default(),
                Some(&raw const blend),
                ULW_ALPHA,
            )
        }
    }
}

struct Context(HDC);

impl Context {
    fn new() -> Returned<Self> {
        // SAFETY: with no context to be like, it is like the screen.
        let context = unsafe { CreateCompatibleDC(None) };
        if context.is_invalid() {
            Err(Error::from_thread())
        } else {
            Ok(Self(context))
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: it was made in `new` and is used only through this.
        let _deleted = unsafe { DeleteDC(self.0) };
    }
}
