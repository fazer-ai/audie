//! The highlight in Chromium browsers and Electron apps: their accessibility
//! mode, turned on while they are read from, and their text placed by
//! walking the page's words with text markers (see [`word_walk`]).
//!
//! Every call here runs off the main thread, on the anchor lookup or the
//! highlight's worker, with a short messaging timeout: while Chromium
//! switches modes its answers can wait for seconds, and a query that times
//! out only costs a tick.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use super::ax::{self, CFTypeRef, Cf};
use super::font_guess::{Guesser, Style};
use crate::in_place::chromium::{family_of, Family, Lease, ModeSwitch};
use crate::in_place::controller::{SurfaceError, TextSurface, WindowState};
use crate::in_place::display_map::same_text;
use crate::in_place::font_match::{sample_ranges, Seen, MIN_SAMPLES};
use crate::in_place::geometry::{Bounds, Rect, WordFont};
use crate::in_place::word_walk::{Leaves, Markers, WordWalk};

/// How long after the selection is read the first word is asked again,
/// while the page's rectangles are not there yet: Chromium applies the mode
/// about two seconds after it is asked for (three on a heavy page), then
/// rebuilds what it exposes.
const WARMUP: Duration = Duration::from_secs(10);

/// How many times words are sampled for the fonts of one selection: once
/// as the first word is drawn, and again at a style none of them had.
const MAX_SAMPLINGS: usize = 4;

/// How long one sampling of the page's words may take on the worker.
const SAMPLE_BUDGET: Duration = Duration::from_millis(250);

/// Chromium answers "not implemented" to the attribute it applies anyway.
const AX_ERROR_ATTRIBUTE_UNSUPPORTED_BUT_APPLIED: i32 = -25208;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        attribute: CFTypeRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementSetAttributeValue(
        element: CFTypeRef,
        attribute: CFTypeRef,
        value: CFTypeRef,
    ) -> i32;
    fn AXUIElementGetTypeID() -> usize;
    fn AXTextMarkerGetTypeID() -> usize;
    fn AXTextMarkerRangeGetTypeID() -> usize;
    fn AXTextMarkerRangeCreate(
        alloc: *const std::ffi::c_void,
        start: CFTypeRef,
        end: CFTypeRef,
    ) -> CFTypeRef;
    fn AXTextMarkerRangeCopyStartMarker(range: CFTypeRef) -> CFTypeRef;
    fn AXTextMarkerRangeCopyEndMarker(range: CFTypeRef) -> CFTypeRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    static kCFBooleanFalse: CFTypeRef;
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFEqual(a: CFTypeRef, b: CFTypeRef) -> bool;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> bool;
    fn CFNumberGetTypeID() -> usize;
}

fn is(value: &Cf, type_id: usize) -> bool {
    unsafe { CFGetTypeID(value.as_ptr()) == type_id }
}

/// The family of the app with process `pid`, when it is a Chromium browser
/// or an Electron app.
pub fn family(pid: i32) -> Option<Family> {
    let app = objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
    let bundle_id = app.bundleIdentifier().map(|id| id.to_string());
    family_of(bundle_id.as_deref(), has_electron(pid))
}

/// Whether the bundle of process `pid` holds the Electron framework.
fn has_electron(pid: i32) -> bool {
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let len = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if len <= 0 {
        return false;
    }
    let path = String::from_utf8_lossy(&buf[..len as usize]).into_owned();
    let Some(at) = path.find(".app/Contents/MacOS/") else {
        return false;
    };
    std::path::Path::new(&path[..at + ".app".len()])
        .join("Contents/Frameworks/Electron Framework.framework")
        .exists()
}

static LEASE: LazyLock<Mutex<Lease>> = LazyLock::new(|| Mutex::new(Lease::default()));

fn lease() -> std::sync::MutexGuard<'static, Lease> {
    LEASE.lock().unwrap_or_else(|p| p.into_inner())
}

fn app_element(pid: i32) -> Option<Cf> {
    let app = Cf::owned(unsafe { AXUIElementCreateApplication(pid) })?;
    ax::set_timeout(&app, ax::CAPTURE_TIMEOUT_SECS);
    Some(app)
}

/// The app is gone: nothing left to turn off.
const AX_ERROR_INVALID_ELEMENT: i32 = -25202;

/// The app has no value for the attribute: never set, so off.
const AX_ERROR_NO_VALUE: i32 = -25212;
/// The app does not know the attribute: off as well.
const AX_ERROR_ATTRIBUTE_UNSUPPORTED: i32 = -25205;

/// Whether the app's attribute reads as on. An attribute the app has no
/// value for, or does not know, reads as off (Electron answers so before it
/// is ever set). `None` when the app did not answer (Chromium can time out
/// while it switches modes) or answered with something that is not a flag:
/// unknown is never taken as off, or a mode another app turned on could be
/// claimed and later turned off.
fn mode_on(app: &Cf, attribute: &str) -> Option<bool> {
    let name = ax::cf_string(attribute);
    let mut raw: CFTypeRef = std::ptr::null_mut();
    let code = unsafe { AXUIElementCopyAttributeValue(app.as_ptr(), name.as_ptr(), &mut raw) };
    match code {
        0 => {}
        AX_ERROR_NO_VALUE | AX_ERROR_ATTRIBUTE_UNSUPPORTED => return Some(false),
        _ => return None,
    }
    let Some(value) = Cf::owned(raw) else {
        return Some(false);
    };
    flag_value(&value)
}

fn flag_value(value: &Cf) -> Option<bool> {
    unsafe {
        if is(value, CFBooleanGetTypeID()) {
            Some(CFBooleanGetValue(value.as_ptr()))
        } else if is(value, CFNumberGetTypeID()) {
            ax::to_i64(value).map(|n| n != 0)
        } else {
            None
        }
    }
}

fn set_mode(app: &Cf, attribute: &str, on: bool) -> i32 {
    let name = ax::cf_string(attribute);
    let value = unsafe {
        if on {
            kCFBooleanTrue
        } else {
            kCFBooleanFalse
        }
    };
    unsafe { AXUIElementSetAttributeValue(app.as_ptr(), name.as_ptr(), value) }
}

/// The running apps' side of the mode.
struct AxSwitch;

impl ModeSwitch for AxSwitch {
    fn is_on(&self, pid: i32, family: Family) -> Option<bool> {
        mode_on(&app_element(pid)?, family.attribute())
    }

    fn turn_on(&self, pid: i32, family: Family) -> bool {
        let Some(app) = app_element(pid) else {
            return false;
        };
        match set_mode(&app, family.attribute(), true) {
            0 | AX_ERROR_ATTRIBUTE_UNSUPPORTED_BUT_APPLIED => true,
            code => {
                log::debug!(
                    "In-place highlight: {} not set in pid {pid} ({code})",
                    family.attribute()
                );
                false
            }
        }
    }
}

/// Turns on the complete accessibility mode of process `pid`, unless it is
/// on already. Only a mode turned on here is turned off later.
pub fn request_mode(pid: i32, family: Family) {
    let requested = lease().request(pid, family, Instant::now(), &AxSwitch);
    log::debug!(
        "In-place highlight: {} in pid {pid}: {requested:?}",
        family.attribute()
    );
}

/// Turns the modes of `apps` off. Returns the ones the app did not take
/// (busy, or the call timed out). An app that is gone has nothing to turn
/// off.
fn turn_off(apps: Vec<(i32, Family)>) -> Vec<(i32, Family)> {
    let mut failed = Vec::new();
    for (pid, family) in apps {
        let Some(app) = app_element(pid) else {
            continue;
        };
        let code = set_mode(&app, family.attribute(), false);
        log::debug!(
            "In-place highlight: turned {} off in pid {pid} ({code})",
            family.attribute()
        );
        match code {
            0 | AX_ERROR_ATTRIBUTE_UNSUPPORTED_BUT_APPLIED | AX_ERROR_INVALID_ELEMENT => {}
            _ => failed.push((pid, family)),
        }
    }
    failed
}

/// A reading ended: the modes turned on for it go off a moment later.
pub fn reading_ended() {
    lease().reading_ended(Instant::now());
}

/// Turns off what is due, with no reading being followed, and tells when
/// the next is due.
pub fn release_due() -> Option<Instant> {
    let now = Instant::now();
    let due = lease().take_due(now);
    let failed = turn_off(due.clone());
    let mut lease = lease();
    for (pid, family) in due {
        if failed.contains(&(pid, family)) {
            if !lease.release_failed(pid, family, Instant::now()) {
                log::debug!("In-place highlight: gave up turning the mode off in pid {pid}");
            }
        } else {
            lease.released(pid);
        }
    }
    lease.due()
}

/// Turns off every mode the highlight turned on (the app is quitting).
/// Waits at most `limit`, and never on a lock held by whoever panicked.
pub fn release_all(limit: Duration) {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("in-place-release".into())
        .spawn(move || {
            let apps = match LEASE.try_lock() {
                Ok(mut lease) => lease.take_all(),
                Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner().take_all(),
                Err(std::sync::TryLockError::WouldBlock) => Vec::new(),
            };
            let _ = turn_off(apps);
            let _ = tx.send(());
        });
    if spawned.is_ok() {
        let _ = rx.recv_timeout(limit);
    }
}

/// The web area's text markers, as the word walk asks for them.
struct Page {
    web: Cf,
}

impl Page {
    fn marker(&self, name: &str, at: &Cf) -> Result<Option<Cf>, SurfaceError> {
        Ok(ax::param_opt(self.web.as_ptr(), name, at)?
            .filter(|m| is(m, unsafe { AXTextMarkerGetTypeID() })))
    }

    fn range(from: &Cf, to: &Cf) -> Result<Cf, SurfaceError> {
        Cf::owned(unsafe { AXTextMarkerRangeCreate(std::ptr::null(), from.as_ptr(), to.as_ptr()) })
            .ok_or(SurfaceError::Failed)
    }

    fn ends(range: &Cf) -> Option<(Cf, Cf)> {
        if !is(range, unsafe { AXTextMarkerRangeGetTypeID() }) {
            return None;
        }
        let start = Cf::owned(unsafe { AXTextMarkerRangeCopyStartMarker(range.as_ptr()) })?;
        let end = Cf::owned(unsafe { AXTextMarkerRangeCopyEndMarker(range.as_ptr()) })?;
        Some((start, end))
    }
}

/// How many elements the leaf walk of a container looks at.
const MAX_LEAF_NODES: usize = 4000;

impl Markers for Page {
    type Marker = Cf;

    fn next_word_end(&self, at: &Cf) -> Result<Option<Cf>, SurfaceError> {
        self.marker("AXNextWordEndTextMarkerForTextMarker", at)
    }

    fn previous_word_start(&self, at: &Cf) -> Result<Option<Cf>, SurfaceError> {
        self.marker("AXPreviousWordStartTextMarkerForTextMarker", at)
    }

    fn next(&self, at: &Cf) -> Result<Option<Cf>, SurfaceError> {
        self.marker("AXNextTextMarkerForTextMarker", at)
    }

    fn string(&self, from: &Cf, to: &Cf) -> Result<String, SurfaceError> {
        let range = Self::range(from, to)?;
        ax::to_string(&ax::param(
            self.web.as_ptr(),
            "AXStringForTextMarkerRange",
            &range,
        )?)
        .ok_or(SurfaceError::Failed)
    }

    fn same(&self, a: &Cf, b: &Cf) -> bool {
        unsafe { CFEqual(a.as_ptr(), b.as_ptr()) }
    }

    fn leaves(&self, at: &Cf) -> Result<Leaves<Cf>, SurfaceError> {
        let Some(container) = ax::param_opt(self.web.as_ptr(), "AXUIElementForTextMarker", at)?
            .filter(|e| is(e, unsafe { AXUIElementGetTypeID() }))
        else {
            return Ok(Vec::new());
        };
        let mut leaves = Vec::new();
        let mut stack = vec![container];
        let mut seen = 0;
        while let Some(node) = stack.pop() {
            seen += 1;
            if seen > MAX_LEAF_NODES {
                break;
            }
            ax::set_timeout(&node, ax::QUERY_TIMEOUT_SECS);
            if ax::role(node.as_ptr()).as_deref() == Some("AXStaticText") {
                if let Some(ends) =
                    ax::param_opt(self.web.as_ptr(), "AXTextMarkerRangeForUIElement", &node)?
                        .and_then(|r| Self::ends(&r))
                {
                    leaves.push(ends);
                }
                continue;
            }
            if let Ok(children) = ax::attr(node.as_ptr(), "AXChildren") {
                // Pushed in reverse, so the first child is walked first.
                for child in ax::array(&children).into_iter().rev() {
                    stack.push(child);
                }
            }
        }
        Ok(leaves)
    }
}

/// The text of a selection in a Chromium page.
pub struct WebSurface {
    /// The element that holds the selection: the web area, or the text
    /// field the selection is in.
    element: Cf,
    pid: i32,
    family: Family,
    /// The page already gave a word rectangle: an empty one now means its
    /// complete mode went away.
    placed: Cell<bool>,
    page: Page,
    window_id: u32,
    walk: RefCell<WordWalk<Cf>>,
    warm_until: Instant,
    /// The selected text, whose words are sampled to find the page's fonts.
    text: String,
    /// The fonts the page's words are found to be in: Chromium names none.
    fonts: RefCell<Guesser>,
    /// Where the words were sampled from.
    sampled: RefCell<Vec<u32>>,
    /// The starts of the words already sampled, so a word sampled again
    /// from another place does not count twice.
    sampled_words: RefCell<HashSet<u32>>,
}

/// A text marker range's rectangle, text and font, as the page gives them.
struct Placed {
    rect: Rect,
    text: String,
    font: ax::RunFont,
}

impl WebSurface {
    fn placed(&self, range: Range<u32>) -> Option<Placed> {
        let marker = self.range(range).ok()?;
        let web = self.page.web.as_ptr();
        let rect = ax::rect_of(&ax::param(web, "AXBoundsForTextMarkerRange", &marker).ok()?)?;
        let text = ax::to_string(&ax::param(web, "AXStringForTextMarkerRange", &marker).ok()?)?;
        let font =
            ax::run_font(&ax::param(web, "AXAttributedStringForTextMarkerRange", &marker).ok()?)?;
        Some(Placed { rect, text, font })
    }

    /// Sets the selection's words from `from` on in the installed fonts,
    /// to find the ones the page is in. Returns whether any was placed.
    fn sample(&self, from: u32) -> bool {
        let mut fonts = self.fonts.borrow_mut();
        let mut any = false;
        let deadline = Instant::now() + SAMPLE_BUDGET;
        for range in sample_ranges(&self.text, from) {
            // A page slow to answer stops the sampling: the worker also
            // follows the reading, and what was placed so far is used.
            if Instant::now() >= deadline {
                break;
            }
            if self.sampled_words.borrow().contains(&range.start) {
                continue;
            }
            let start = range.start;
            let Some(p) = self.placed(range) else {
                continue;
            };
            // A word wrapped over two lines, or with no width (Chromium
            // gives an emoji none), tells nothing of its font.
            if p.font.name.is_some()
                || p.rect.is_empty()
                || p.rect.h > p.font.size * 1.75
                || p.text.trim().is_empty()
            {
                continue;
            }
            any = true;
            self.sampled_words.borrow_mut().insert(start);
            fonts.add(
                Style::new(p.font.size, p.font.bold, p.font.italic),
                p.text,
                Seen {
                    w: p.rect.w,
                    h: p.rect.h,
                },
            );
        }
        any
    }

    /// The font the app names, or, since Chromium names none, the
    /// installed font its words are found to be in.
    fn font_in_pool(&self, range: Range<u32>) -> Option<WordFont> {
        let start = range.start;
        let placed = self.placed(range)?;
        if let Some(name) = placed.font.name {
            return Some(WordFont {
                name,
                size: placed.font.size,
                baseline: None,
            });
        }
        let style = Style::new(placed.font.size, placed.font.bold, placed.font.italic);
        let seen = Seen {
            w: placed.rect.w,
            h: placed.rect.h,
        };
        // Too few words of this style so far (a sampling cut short, or a
        // style that first shows at the end of one): sample from here.
        if self.fonts.borrow().samples(style) < MIN_SAMPLES {
            let mut sampled = self.sampled.borrow_mut();
            if sampled.len() < MAX_SAMPLINGS && !sampled.contains(&start) && self.sample(start) {
                sampled.push(start);
            }
        }
        // A style none of the sampled words had (an italic word followed
        // by a comma): the word itself is its first sample.
        if !self.fonts.borrow().knows(style)
            && !placed.rect.is_empty()
            && self.sampled_words.borrow_mut().insert(start)
        {
            self.fonts
                .borrow_mut()
                .add(style, placed.text.clone(), seen);
        }
        let font = self.fonts.borrow_mut().font(style, &placed.text, seen);
        if font.is_none() {
            log::debug!(
                "In-place marker: no installed font lands on the page's word ({:.1} by {:.1}, {} points)",
                placed.rect.w,
                placed.rect.h,
                placed.font.size
            );
        }
        font
    }

    fn range(&self, range: Range<u32>) -> Result<Cf, SurfaceError> {
        let (from, to) = self
            .walk
            .borrow_mut()
            .markers(&self.page, range)?
            .ok_or(SurfaceError::Failed)?;
        Page::range(&from, &to)
    }
}

impl WebSurface {
    /// The page gave an empty rectangle after real ones: its complete mode
    /// is gone, most likely turned off by another app (a window manager sets
    /// it to 0 around a resize). The text goes back to the overlay for the
    /// rest of the segment, the mode is not turned on again for the rest of
    /// the reading, and, when it was the highlight's, it is no longer its
    /// to turn off.
    fn lost(&self) -> SurfaceError {
        lease().rectangles_lost(self.pid, self.family, &AxSwitch);
        log::debug!(
            "In-place highlight: pid {} stopped giving word rectangles",
            self.pid
        );
        SurfaceError::Gone
    }

    /// A query that failed after the page gave real rectangles. Chromium
    /// refuses the text marker queries once its complete mode is off, so
    /// when the mode the highlight held now reads as off, someone else
    /// turned it off: the same as [`Self::lost`]. Any other failure stays
    /// one to ask again.
    fn failed(&self, error: SurfaceError) -> SurfaceError {
        if !matches!(error, SurfaceError::Failed)
            || !self.placed.get()
            || !lease().rectangles_lost(self.pid, self.family, &AxSwitch)
        {
            return error;
        }
        log::debug!(
            "In-place highlight: pid {} stopped giving word rectangles, its mode was turned off",
            self.pid
        );
        SurfaceError::Gone
    }
}

impl TextSurface for WebSurface {
    fn bounds(&self, range: Range<u32>) -> Result<Rect, SurfaceError> {
        let rect = self
            .range(range)
            .and_then(|range| {
                ax::rect_of(&ax::param(
                    self.page.web.as_ptr(),
                    "AXBoundsForTextMarkerRange",
                    &range,
                )?)
                .ok_or(SurfaceError::Failed)
            })
            .map_err(|error| self.failed(error))?;
        if rect.is_empty() {
            if self.placed.get() {
                return Err(self.lost());
            }
        } else {
            self.placed.set(true);
        }
        Ok(rect)
    }

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
        let range = self.range(range)?;
        ax::to_string(&ax::param(
            self.page.web.as_ptr(),
            "AXStringForTextMarkerRange",
            &range,
        )?)
        .ok_or(SurfaceError::Failed)
    }

    /// The font the app names, or, since Chromium names none, the
    /// installed font its words are found to be in.
    fn font(&self, range: Range<u32>) -> Option<WordFont> {
        // The worker thread has no autorelease pool of its own, and the
        // fonts are found with AppKit.
        objc2::rc::autoreleasepool(|_| self.font_in_pool(range))
    }

    fn bounds_context(&self) -> Bounds {
        ax::bounds_context(self.element.as_ptr())
    }

    fn window(&self) -> WindowState {
        ax::window_state(self.window_id)
    }

    fn window_id(&self) -> u32 {
        self.window_id
    }

    fn warming(&self) -> bool {
        Instant::now() < self.warm_until
    }
}

/// The web area that holds `element`: itself, or one of its ancestors.
fn web_area(element: &Cf) -> Option<Cf> {
    let mut current = element.clone();
    for _ in 0..12 {
        if ax::role(current.as_ptr()).as_deref() == Some("AXWebArea") {
            return Some(current);
        }
        current = ax::attr(current.as_ptr(), "AXParent").ok()?;
        ax::set_timeout(&current, ax::CAPTURE_TIMEOUT_SECS);
    }
    None
}

/// Whether `element` is inside a web page.
///
/// # Safety
/// `element` is a live `AXUIElementRef` (borrowed).
pub unsafe fn in_web_area(element: CFTypeRef) -> bool {
    Cf::retain(element).is_some_and(|element| {
        ax::set_timeout(&element, ax::CAPTURE_TIMEOUT_SECS);
        web_area(&element).is_some()
    })
}

/// Where `text`, just read as the selection of `element` in a Chromium page,
/// is. `None` when the page does not give the same selection through its
/// text markers.
///
/// # Safety
/// `element` is a live `AXUIElementRef` (borrowed).
pub unsafe fn anchor(element: CFTypeRef, text: &str, family: Family) -> Option<WebSurface> {
    let element = Cf::retain(element)?;
    let pid = ax::pid_of(element.as_ptr())?;
    ax::set_timeout(&element, ax::CAPTURE_TIMEOUT_SECS);
    let web = web_area(&element)?;
    ax::set_timeout(&web, ax::CAPTURE_TIMEOUT_SECS);
    let window_id = ax::window_id(element.as_ptr())?;
    let selection = ax::attr(web.as_ptr(), "AXSelectedTextMarkerRange").ok()?;
    let (start, end) = Page::ends(&selection)?;
    let selected =
        ax::to_string(&ax::param(web.as_ptr(), "AXStringForTextMarkerRange", &selection).ok()?)?;
    if !same_text(&selected, text) {
        log::debug!("In-place highlight: the page's selection is not the text read");
        return None;
    }
    ax::set_timeout(&element, ax::QUERY_TIMEOUT_SECS);
    ax::set_timeout(&web, ax::QUERY_TIMEOUT_SECS);
    Some(WebSurface {
        element,
        pid,
        family,
        placed: Cell::new(false),
        page: Page { web },
        window_id,
        walk: RefCell::new(WordWalk::new(text, start, end)),
        warm_until: Instant::now() + WARMUP,
        text: text.to_string(),
        fonts: RefCell::new(Guesser::default()),
        sampled: RefCell::new(Vec::new()),
        sampled_words: RefCell::new(HashSet::new()),
    })
}
