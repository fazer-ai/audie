//! The source app's text through the Accessibility API: where the selection
//! is (the anchor), and the rectangle and text of a range in it.
//!
//! Two paths place a range, as the probe found:
//! - `AXBoundsForRange` with a `CFRange` (TextEdit, Pages, Notes, Preview,
//!   Terminal, text fields and areas of web pages);
//! - text markers, `AXBoundsForTextMarkerRange` (the body of a page in
//!   Safari, where the selection has no `AXSelectedTextRange`).
//!
//! Every call runs off the main thread with a short messaging timeout set on
//! the element, so an app that hangs costs a tick, not the panel.

use std::ffi::{c_char, c_void, CStr};
use std::ops::Range;
use std::ptr;

use super::super::controller::{SurfaceError, TextSurface, WindowState};
use super::super::display_map::same_text;
use super::super::geometry::{Bounds, Rect, WordFont};
use crate::timeline::Utf16Index;

/// Matches the declarations in `actions.rs` (one signature per symbol).
pub(super) type CFTypeRef = *mut c_void;

/// How long an app may take to answer a query for the highlight.
pub(super) const QUERY_TIMEOUT_SECS: f32 = 0.05;
/// How long the anchor's queries may take, once, as the selection is read.
pub(super) const CAPTURE_TIMEOUT_SECS: f32 = 0.25;

const AX_ERROR_INVALID_ELEMENT: i32 = -25202;
const K_AX_VALUE_CGRECT: u32 = 3;
const K_AX_VALUE_CFRANGE: u32 = 4;
const K_CF_NUMBER_SINT64: isize = 4;
const K_CF_NUMBER_FLOAT64: isize = 6;
const UTF8: u32 = 0x0800_0100;
const K_CG_WINDOW_LIST_INCLUDING_WINDOW: u32 = 1 << 3;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CFRange {
    location: isize,
    length: isize,
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        attribute: CFTypeRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(
        element: CFTypeRef,
        attribute: CFTypeRef,
        parameter: CFTypeRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, timeout_secs: f32) -> i32;
    fn AXUIElementGetPid(element: CFTypeRef, pid: *mut i32) -> i32;
    fn AXValueCreate(value_type: u32, value: *const c_void) -> CFTypeRef;
    fn AXValueGetValue(value: CFTypeRef, value_type: u32, out: *mut c_void) -> bool;
    fn AXValueGetTypeID() -> usize;
    fn AXTextMarkerRangeGetTypeID() -> usize;
    fn AXTextMarkerRangeCopyStartMarker(range: CFTypeRef) -> CFTypeRef;
    /// Private but stable since 10.x, the only way from an AX window to its
    /// window number (what `CGWindowList` and `orderWindow:relativeTo:`
    /// take).
    fn _AXUIElementGetWindow(element: CFTypeRef, window: *mut u32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFTypeArrayCallBacks: c_void;
    static kCFBooleanTrue: CFTypeRef;
    static kCFPreferencesAnyApplication: CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFStringCreateWithBytes(
        alloc: *const c_void,
        bytes: *const u8,
        num_bytes: i64,
        encoding: u32,
        is_external: bool,
    ) -> CFTypeRef;
    fn CFStringGetLength(s: CFTypeRef) -> i64;
    fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, size: i64, encoding: u32) -> bool;
    fn CFStringGetCharacters(s: CFTypeRef, range: CFRange, buffer: *mut u16);
    fn CFNumberCreate(alloc: *const c_void, number_type: isize, value: *const c_void) -> CFTypeRef;
    fn CFNumberGetValue(number: CFTypeRef, number_type: isize, value: *mut c_void) -> bool;
    fn CFArrayCreate(
        alloc: *const c_void,
        values: *const CFTypeRef,
        count: isize,
        callbacks: *const c_void,
    ) -> CFTypeRef;
    fn CFArrayGetTypeID() -> usize;
    fn CFArrayGetCount(array: CFTypeRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CFTypeRef, index: isize) -> CFTypeRef;
    fn CFDictionaryGetValue(dict: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFAttributedStringGetTypeID() -> usize;
    fn CFAttributedStringGetLength(s: CFTypeRef) -> isize;
    fn CFAttributedStringGetAttributeAndLongestEffectiveRange(
        s: CFTypeRef,
        location: isize,
        name: CFTypeRef,
        in_range: CFRange,
        longest: *mut CFRange,
    ) -> CFTypeRef;
    fn CFPreferencesCopyAppValue(key: CFTypeRef, app: CFTypeRef) -> CFTypeRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    static kCGWindowBounds: CFTypeRef;
    static kCGWindowIsOnscreen: CFTypeRef;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFTypeRef;
    fn CGRectMakeWithDictionaryRepresentation(dict: CFTypeRef, rect: *mut CGRect) -> bool;
    fn CGMainDisplayID() -> u32;
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
}

/// An owned Core Foundation reference, released on drop.
pub struct Cf(CFTypeRef);

// Core Foundation objects (AX elements included) may be retained, released
// and queried from any thread.
unsafe impl Send for Cf {}
unsafe impl Sync for Cf {}

impl Cf {
    /// Takes a +1 reference (a Copy or Create result). `None` for null.
    pub(super) fn owned(ptr: CFTypeRef) -> Option<Cf> {
        // Lazily: a wrapper built for a null pointer and dropped would
        // release null, which crashes.
        (!ptr.is_null()).then(|| Cf(ptr))
    }

    /// Retains a borrowed reference.
    pub fn retain(ptr: *mut c_void) -> Option<Cf> {
        if ptr.is_null() {
            return None;
        }
        Some(Cf(unsafe { CFRetain(ptr) }))
    }

    pub fn as_ptr(&self) -> CFTypeRef {
        self.0
    }
}

impl Clone for Cf {
    fn clone(&self) -> Cf {
        if self.0.is_null() {
            return Cf(self.0);
        }
        Cf(unsafe { CFRetain(self.0) })
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // `CFRelease(NULL)` crashes: never release a null reference, however
        // the wrapper came to hold one.
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

pub(super) fn cf_string(text: &str) -> Cf {
    Cf(unsafe {
        CFStringCreateWithBytes(ptr::null(), text.as_ptr(), text.len() as i64, UTF8, false)
    })
}

/// The text of a CFString. A string that is not valid UTF-16 comes back
/// with U+FFFD in place of what does not convert: Chromium splits an emoji
/// into two words, each half a surrogate pair, and the half would otherwise
/// read as no answer at all.
pub(super) fn to_string(value: &Cf) -> Option<String> {
    unsafe {
        if CFGetTypeID(value.0) != CFStringGetTypeID() {
            return None;
        }
        let len = CFStringGetLength(value.0);
        let size = len * 4 + 1;
        let mut buf = vec![0u8; size as usize];
        if CFStringGetCString(value.0, buf.as_mut_ptr() as *mut c_char, size, UTF8) {
            if let Ok(text) = CStr::from_ptr(buf.as_ptr() as *const c_char).to_str() {
                return Some(text.to_owned());
            }
        }
        let mut units = vec![0u16; len as usize];
        CFStringGetCharacters(
            value.0,
            CFRange {
                location: 0,
                length: len as isize,
            },
            units.as_mut_ptr(),
        );
        Some(String::from_utf16_lossy(&units))
    }
}

pub(super) fn to_i64(value: &Cf) -> Option<i64> {
    unsafe {
        if CFGetTypeID(value.0) != CFNumberGetTypeID() {
            return None;
        }
        let mut n: i64 = 0;
        CFNumberGetValue(
            value.0,
            K_CF_NUMBER_SINT64,
            &mut n as *mut i64 as *mut c_void,
        )
        .then_some(n)
    }
}

/// The elements of a `CFArray`, retained.
pub(super) fn array(value: &Cf) -> Vec<Cf> {
    unsafe {
        if CFGetTypeID(value.0) != CFArrayGetTypeID() {
            return Vec::new();
        }
        (0..CFArrayGetCount(value.0))
            .filter_map(|i| Cf::retain(CFArrayGetValueAtIndex(value.0, i)))
            .collect()
    }
}

/// A borrowed `CFNumber` as a float.
fn borrowed_f64(value: CFTypeRef) -> Option<f64> {
    unsafe {
        if value.is_null() || CFGetTypeID(value) != CFNumberGetTypeID() {
            return None;
        }
        let mut n: f64 = 0.0;
        CFNumberGetValue(
            value,
            K_CF_NUMBER_FLOAT64,
            &mut n as *mut f64 as *mut c_void,
        )
        .then_some(n)
    }
}

fn number(n: i64) -> Cf {
    Cf(unsafe {
        CFNumberCreate(
            ptr::null(),
            K_CF_NUMBER_SINT64,
            &n as *const i64 as *const c_void,
        )
    })
}

fn ax_value<T: Default>(value: &Cf, kind: u32) -> Option<T> {
    unsafe {
        if CFGetTypeID(value.0) != AXValueGetTypeID() {
            return None;
        }
        let mut out = T::default();
        AXValueGetValue(value.0, kind, &mut out as *mut T as *mut c_void).then_some(out)
    }
}

fn range_value(range: Range<u32>) -> Cf {
    let r = CFRange {
        location: range.start as isize,
        length: (range.end - range.start) as isize,
    };
    Cf(unsafe { AXValueCreate(K_AX_VALUE_CFRANGE, &r as *const CFRange as *const c_void) })
}

pub(super) fn error(code: i32) -> SurfaceError {
    if code == AX_ERROR_INVALID_ELEMENT {
        SurfaceError::Gone
    } else {
        SurfaceError::Failed
    }
}

pub(super) fn attr(element: CFTypeRef, name: &str) -> Result<Cf, SurfaceError> {
    let name = cf_string(name);
    let mut value: CFTypeRef = ptr::null_mut();
    let code = unsafe { AXUIElementCopyAttributeValue(element, name.0, &mut value) };
    if code != 0 {
        return Err(error(code));
    }
    Cf::owned(value).ok_or(SurfaceError::Failed)
}

/// A parameterized attribute that may have no value: `Ok(None)` when the
/// app answers with none.
pub(super) fn param_opt(
    element: CFTypeRef,
    name: &str,
    parameter: &Cf,
) -> Result<Option<Cf>, SurfaceError> {
    const NO_VALUE: i32 = -25212;
    let name = cf_string(name);
    let mut value: CFTypeRef = ptr::null_mut();
    let code = unsafe {
        AXUIElementCopyParameterizedAttributeValue(element, name.0, parameter.0, &mut value)
    };
    match code {
        0 => Ok(Cf::owned(value)),
        NO_VALUE => Ok(None),
        code => Err(error(code)),
    }
}

/// The process of an element.
pub(super) fn pid_of(element: CFTypeRef) -> Option<i32> {
    let mut pid = 0;
    (unsafe { AXUIElementGetPid(element, &mut pid) } == 0).then_some(pid)
}

/// Bounds the time an app may take to answer queries on `element`.
pub(super) fn set_timeout(element: &Cf, secs: f32) {
    unsafe { AXUIElementSetMessagingTimeout(element.0, secs) };
}

pub(super) fn param(element: CFTypeRef, name: &str, parameter: &Cf) -> Result<Cf, SurfaceError> {
    let name = cf_string(name);
    let mut value: CFTypeRef = ptr::null_mut();
    let code = unsafe {
        AXUIElementCopyParameterizedAttributeValue(element, name.0, parameter.0, &mut value)
    };
    if code != 0 {
        return Err(error(code));
    }
    Cf::owned(value).ok_or(SurfaceError::Failed)
}

pub(super) fn rect_of(value: &Cf) -> Option<Rect> {
    ax_value::<CGRect>(value, K_AX_VALUE_CGRECT)
        .map(|r| Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height))
}

pub(super) fn frame_of(element: CFTypeRef) -> Option<Rect> {
    let position = attr(element, "AXPosition").ok()?;
    let size = attr(element, "AXSize").ok()?;
    let p = ax_value::<CGPoint>(&position, 1)?;
    let s = ax_value::<CGSize>(&size, 2)?;
    Some(Rect::new(p.x, p.y, s.width, s.height))
}

pub(super) fn role(element: CFTypeRef) -> Option<String> {
    attr(element, "AXRole").ok().and_then(|v| to_string(&v))
}

/// How a range of the selection is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    /// `AXBoundsForRange` and `AXStringForRange` with a `CFRange`.
    Range,
    /// `AXBoundsForTextMarkerRange` and `AXStringForTextMarkerRange`, with
    /// markers from `AXTextMarkerForIndex`.
    Marker,
}

/// Where a selection was in its app when it was read.
pub struct Anchor {
    element: Cf,
    pub pid: i32,
    pub window_id: u32,
    pub path: PathKind,
    /// UTF-16 index of the selection's first unit in the element's text.
    pub start: u32,
}

/// The range or marker range for an absolute UTF-16 range.
fn path_range(element: CFTypeRef, path: PathKind, range: Range<u32>) -> Result<Cf, SurfaceError> {
    match path {
        PathKind::Range => Ok(range_value(range)),
        PathKind::Marker => {
            let a = param(
                element,
                "AXTextMarkerForIndex",
                &number(i64::from(range.start)),
            )?;
            let b = param(
                element,
                "AXTextMarkerForIndex",
                &number(i64::from(range.end)),
            )?;
            let pair = [a.0, b.0];
            let array = Cf(unsafe {
                CFArrayCreate(
                    ptr::null(),
                    pair.as_ptr(),
                    2,
                    &kCFTypeArrayCallBacks as *const c_void,
                )
            });
            param(element, "AXTextMarkerRangeForUnorderedTextMarkers", &array)
        }
    }
}

fn path_bounds(
    element: CFTypeRef,
    path: PathKind,
    range: Range<u32>,
) -> Result<Rect, SurfaceError> {
    let r = path_range(element, path, range)?;
    let name = match path {
        PathKind::Range => "AXBoundsForRange",
        PathKind::Marker => "AXBoundsForTextMarkerRange",
    };
    rect_of(&param(element, name, &r)?).ok_or(SurfaceError::Failed)
}

fn path_string(
    element: CFTypeRef,
    path: PathKind,
    range: Range<u32>,
) -> Result<String, SurfaceError> {
    let r = path_range(element, path, range)?;
    let name = match path {
        PathKind::Range => "AXStringForRange",
        PathKind::Marker => "AXStringForTextMarkerRange",
    };
    to_string(&param(element, name, &r)?).ok_or(SurfaceError::Failed)
}

/// The font Accessibility gives over a whole attributed string: `AXFont`,
/// a dictionary with `AXFontSize` and, in most apps, `AXFontName`. Chromium
/// gives no name, only `AXFontBold` and `AXFontItalic`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct RunFont {
    pub name: Option<String>,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

/// The font of an attributed string from Accessibility, when one font runs
/// through all of it.
pub(super) fn run_font(value: &Cf) -> Option<RunFont> {
    unsafe {
        if CFGetTypeID(value.0) != CFAttributedStringGetTypeID() {
            return None;
        }
        let len = CFAttributedStringGetLength(value.0);
        if len < 1 {
            return None;
        }
        // The run of the font alone: a color or a spelling mark changing
        // inside the word does not change its font.
        let key = cf_string("AXFont");
        let mut run = CFRange::default();
        let font = CFAttributedStringGetAttributeAndLongestEffectiveRange(
            value.0,
            0,
            key.0,
            CFRange {
                location: 0,
                length: len,
            },
            &mut run,
        );
        if run.location != 0 || run.length < len {
            return None;
        }
        if font.is_null() || CFGetTypeID(font) != CFDictionaryGetTypeID() {
            return None;
        }
        let name_key = cf_string("AXFontName");
        let name = Cf::retain(CFDictionaryGetValue(font, name_key.0))
            .and_then(|n| to_string(&n))
            .filter(|n| !n.is_empty());
        let size_key = cf_string("AXFontSize");
        let size = borrowed_f64(CFDictionaryGetValue(font, size_key.0))?;
        let flag = |name: &str| {
            let key = cf_string(name);
            let value = CFDictionaryGetValue(font, key.0);
            // A CFBoolean, or a CFNumber in some apps.
            ptr::eq(value, kCFBooleanTrue) || borrowed_f64(value).is_some_and(|v| v != 0.0)
        };
        (size.is_finite() && size > 0.0).then(|| RunFont {
            name,
            size,
            bold: flag("AXFontBold"),
            italic: flag("AXFontItalic"),
        })
    }
}

/// The font of an attributed string from Accessibility, when one font runs
/// through all of it and the app names it.
pub(super) fn font_of(value: &Cf) -> Option<WordFont> {
    let run = run_font(value)?;
    Some(WordFont {
        name: run.name?,
        size: run.size,
        baseline: None,
    })
}

fn path_font(element: CFTypeRef, path: PathKind, range: Range<u32>) -> Option<WordFont> {
    let r = path_range(element, path, range).ok()?;
    let name = match path {
        PathKind::Range => "AXAttributedStringForRange",
        PathKind::Marker => "AXAttributedStringForTextMarkerRange",
    };
    font_of(&param(element, name, &r).ok()?)
}

/// The window number of the window an element is in.
pub(super) fn window_id(element: CFTypeRef) -> Option<u32> {
    let window = attr(element, "AXWindow")
        .or_else(|_| attr(element, "AXTopLevelUIElement"))
        .ok()?;
    let mut id: u32 = 0;
    (unsafe { _AXUIElementGetWindow(window.0, &mut id) } == 0 && id != 0).then_some(id)
}

/// The selection's start and path in `element`, checked: the app must give
/// back `text` for the range it claims. `None` when no path does.
fn locate(element: CFTypeRef, text: &str) -> Option<(PathKind, u32)> {
    let len = Utf16Index::new(text).u16_len();
    if let Ok(range) = attr(element, "AXSelectedTextRange") {
        if let Some(r) = ax_value::<CFRange>(&range, K_AX_VALUE_CFRANGE) {
            let start = u32::try_from(r.location).ok()?;
            if path_string(element, PathKind::Range, start..start + len)
                .is_ok_and(|s| same_text(&s, text))
            {
                return Some((PathKind::Range, start));
            }
        }
    }
    let markers = attr(element, "AXSelectedTextMarkerRange").ok()?;
    // Safari does not answer `AXStartTextMarkerForTextMarkerRange`: the
    // start marker comes from the range itself.
    let start_marker = match param(element, "AXStartTextMarkerForTextMarkerRange", &markers) {
        Ok(marker) => marker,
        Err(_) if unsafe { CFGetTypeID(markers.0) == AXTextMarkerRangeGetTypeID() } => {
            Cf::owned(unsafe { AXTextMarkerRangeCopyStartMarker(markers.0) })?
        }
        Err(_) => return None,
    };
    let start = to_i64(&param(element, "AXIndexForTextMarker", &start_marker).ok()?)?;
    let start = u32::try_from(start).ok()?;
    path_string(element, PathKind::Marker, start..start + len)
        .is_ok_and(|s| same_text(&s, text))
        .then_some((PathKind::Marker, start))
}

/// Records where `text`, just read as the selection of `element`, is.
/// `None` when the app gives no way to place it.
///
/// # Safety
/// `element` is a live `AXUIElementRef` (borrowed).
pub unsafe fn anchor(element: *mut c_void, text: &str) -> Option<Anchor> {
    let element = Cf::retain(element)?;
    AXUIElementSetMessagingTimeout(element.0, CAPTURE_TIMEOUT_SECS);
    let mut pid = 0;
    if AXUIElementGetPid(element.0, &mut pid) != 0 {
        return None;
    }
    let (path, start) = locate(element.0, text)?;
    let window_id = window_id(element.0)?;
    AXUIElementSetMessagingTimeout(element.0, QUERY_TIMEOUT_SECS);
    Some(Anchor {
        element,
        pid,
        window_id,
        path,
        start,
    })
}

/// The selected text of a web page, which WebKit gives only through text
/// markers (`AXSelectedText` has no value there), with the element that
/// holds it: `element` or one of its first ancestors.
///
/// # Safety
/// `element` is a live `AXUIElementRef` (borrowed).
/// Every call gets what is left before `deadline`, when there is one (a
/// continuation bounds the whole selection read), and the walk stops there.
pub unsafe fn marker_selection(
    element: *mut c_void,
    deadline: Option<std::time::Instant>,
) -> Option<(String, Cf)> {
    let mut current = Cf::retain(element)?;
    // What is left of the budget, in seconds, or `None` once it is spent.
    let left = || match deadline {
        None => Some(CAPTURE_TIMEOUT_SECS),
        Some(at) => {
            let secs = at
                .saturating_duration_since(std::time::Instant::now())
                .as_secs_f32();
            (secs > 0.001).then(|| secs.min(CAPTURE_TIMEOUT_SECS))
        }
    };
    for _ in 0..4 {
        AXUIElementSetMessagingTimeout(current.0, left()?);
        if let Ok(markers) = attr(current.0, "AXSelectedTextMarkerRange") {
            if let Some(text) = param(current.0, "AXStringForTextMarkerRange", &markers)
                .ok()
                .and_then(|v| to_string(&v))
                .filter(|t| !t.trim().is_empty())
            {
                return Some((text, current));
            }
        }
        AXUIElementSetMessagingTimeout(current.0, left()?);
        current = attr(current.0, "AXParent").ok()?;
    }
    None
}

/// The source app's text from an [`Anchor`].
pub struct AxSurface {
    anchor: Anchor,
}

impl AxSurface {
    pub fn new(anchor: Anchor) -> Self {
        Self { anchor }
    }

    fn absolute(&self, range: Range<u32>) -> Range<u32> {
        self.anchor.start + range.start..self.anchor.start + range.end
    }
}

impl TextSurface for AxSurface {
    fn bounds(&self, range: Range<u32>) -> Result<Rect, SurfaceError> {
        path_bounds(
            self.anchor.element.0,
            self.anchor.path,
            self.absolute(range),
        )
    }

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
        path_string(
            self.anchor.element.0,
            self.anchor.path,
            self.absolute(range),
        )
    }

    fn font(&self, range: Range<u32>) -> Option<WordFont> {
        path_font(
            self.anchor.element.0,
            self.anchor.path,
            self.absolute(range),
        )
    }

    fn bounds_context(&self) -> Bounds {
        bounds_context(self.anchor.element.0)
    }

    fn window(&self) -> WindowState {
        window_state(self.anchor.window_id)
    }

    fn window_id(&self) -> u32 {
        self.anchor.window_id
    }
}

/// The frame of `element`, its part left visible by every scroll area
/// around it up to its window, and the screens.
pub(super) fn bounds_context(element: CFTypeRef) -> Bounds {
    let parent = attr(element, "AXParent").ok();
    let element = frame_of(element);
    // The element cut by every scroll area around it, up to its window.
    let mut visible = element;
    let mut current = parent;
    for _ in 0..12 {
        let Some(node) = current else { break };
        unsafe { AXUIElementSetMessagingTimeout(node.0, QUERY_TIMEOUT_SECS) };
        let r = role(node.0).unwrap_or_default();
        if r == "AXScrollArea" || r == "AXWindow" {
            if let Some(frame) = frame_of(node.0) {
                visible = Some(match visible {
                    Some(v) => v
                        .intersection(&frame)
                        .unwrap_or(Rect::new(frame.x, frame.y, 0.0, 0.0)),
                    None => frame,
                });
            }
        }
        if r == "AXWindow" {
            break;
        }
        current = attr(node.0, "AXParent").ok();
    }
    Bounds {
        element,
        visible,
        screens: screens(),
    }
}

/// The frames of the active displays, in global coordinates with the
/// origin at the top left of the main display (the AX space).
pub fn screens() -> Vec<Rect> {
    let mut ids = [0u32; 16];
    let mut count = 0u32;
    if unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) } != 0 {
        return Vec::new();
    }
    ids[..count as usize]
        .iter()
        .map(|&id| {
            let r = unsafe { CGDisplayBounds(id) };
            Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
        })
        .collect()
}

/// The height of the main display, which AppKit's coordinates start from.
pub fn main_height() -> f64 {
    unsafe { CGDisplayBounds(CGMainDisplayID()) }.size.height
}

/// Where a window is: its bounds, and whether it is on screen (false when
/// minimized, on another Space or closed).
pub(super) fn window_state(id: u32) -> WindowState {
    let gone = WindowState {
        frame: None,
        onscreen: false,
    };
    let Some(list) =
        Cf::owned(unsafe { CGWindowListCopyWindowInfo(K_CG_WINDOW_LIST_INCLUDING_WINDOW, id) })
    else {
        return gone;
    };
    if unsafe { CFArrayGetCount(list.0) } < 1 {
        return gone;
    }
    let info = unsafe { CFArrayGetValueAtIndex(list.0, 0) };
    let mut rect = CGRect::default();
    let bounds = unsafe { CFDictionaryGetValue(info, kCGWindowBounds) };
    let frame = (!bounds.is_null()
        && unsafe { CGRectMakeWithDictionaryRepresentation(bounds, &mut rect) })
    .then(|| {
        Rect::new(
            rect.origin.x,
            rect.origin.y,
            rect.size.width,
            rect.size.height,
        )
    });
    let onscreen = unsafe { CFDictionaryGetValue(info, kCGWindowIsOnscreen) };
    WindowState {
        frame,
        onscreen: !onscreen.is_null() && ptr::eq(onscreen, unsafe { kCFBooleanTrue }),
    }
}

/// Whether the system appearance is dark (the source app follows it unless
/// it overrides it, which this cannot see).
pub fn dark_appearance() -> bool {
    let key = cf_string("AppleInterfaceStyle");
    Cf::owned(unsafe { CFPreferencesCopyAppValue(key.0, kCFPreferencesAnyApplication) })
        .and_then(|v| to_string(&v))
        .is_some_and(|style| style.eq_ignore_ascii_case("dark"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCharacters(
            alloc: *const c_void,
            chars: *const u16,
            num_chars: isize,
        ) -> CFTypeRef;
    }

    fn utf16(units: &[u16]) -> Cf {
        Cf(unsafe {
            CFStringCreateWithCharacters(ptr::null(), units.as_ptr(), units.len() as isize)
        })
    }

    #[test]
    fn a_string_reads_as_it_is() {
        assert_eq!(to_string(&cf_string("além 🙂")).as_deref(), Some("além 🙂"));
        assert_eq!(to_string(&cf_string("")).as_deref(), Some(""));
    }

    #[test]
    fn half_an_emoji_reads_as_a_replacement_character() {
        // The low half of U+1F642, as Chromium gives the second word of the emoji.
        assert_eq!(to_string(&utf16(&[0xDE42])).as_deref(), Some("\u{FFFD}"));
        assert_eq!(
            to_string(&utf16(&[0x61, 0xD83D, 0x62])).as_deref(),
            Some("a\u{FFFD}b")
        );
    }
}
