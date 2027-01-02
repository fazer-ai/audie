//! What is on the screen, for a text that was read from a picture of it. It is under the permission
//! the picture was taken with.
#![allow(
    unsafe_code,
    reason = "ScreenCaptureKit is generated without safety notes"
)]

use std::process;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use audie_inplace::picture::{Display, Pixels, Screens};
use audie_inplace::space::{AxPoints, Rect, Scale};
use audie_inplace::{WindowRef, WindowState};
use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::{AnyThread as _, available};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGDataProvider, CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode,
    CGEventSource, CGEventSourceStateID, CGEventType, CGImage, CGPreflightScreenCaptureAccess,
};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCRunningApplication, SCScreenshotManager, SCShareableContent,
    SCStreamConfiguration,
};

use super::Mac;
use super::film::{Film, Stills};
use super::windows::{displays, front_window, rect};
use crate::host::{WindowNumber, Windows as _};

/// A picture of a whole screen takes a tenth of this.
const PATIENCE: Duration = Duration::from_secs(1);

/// Whether the screen can be looked at without a question to the person.
pub(crate) fn can_look() -> bool {
    available!(macos = 14.0) && CGPreflightScreenCaptureAccess()
}

#[derive(Default)]
pub(crate) struct MacScreens {
    /// What can be seen on the screens, asked again only when something is missing in it.
    shareable: Mutex<Option<Shareable>>,
    film: Mutex<Option<Filmed>>,
    /// Under the scrolls so far, and where the window in front is.
    stills: Mutex<Stills<(u32, Option<Rect<AxPoints>>)>>,
}

/// The film of a part of a display, which is looked at all the time.
struct Filmed {
    display: CGDirectDisplayID,
    area: Rect<AxPoints>,
    /// `None` when it did not start. Like one that stopped, it is not tried again: macOS counts each.
    film: Option<Film>,
    /// Whether what this app draws stays out of it.
    is_without_this_app: bool,
}

struct Shareable(Retained<SCShareableContent>);

#[allow(clippy::non_send_fields_in_send_ty, reason = "see below")]
// SAFETY: it is a list that never changes, which the framework itself makes on another thread.
unsafe impl Send for Shareable {}

struct Picture(CFRetained<CGImage>);

#[allow(clippy::non_send_fields_in_send_ty, reason = "see below")]
// SAFETY: a `CGImage` never changes, and Core Graphics takes one on any thread.
unsafe impl Send for Picture {}

impl Screens<AxPoints> for MacScreens {
    fn displays(&self) -> Vec<Display<AxPoints>> {
        let displays = displays().into_iter().map(|id| Display {
            frame: rect(CGDisplayBounds(id)),
            pixels: pixels_in_a_point(id),
            scale: Scale::ONE,
        });
        displays.collect()
    }

    fn pixels(&self, display: &Display<AxPoints>, area: Rect<AxPoints>) -> Option<Pixels> {
        let id = id_of(display)?;
        autoreleasepool(|_| {
            let (filter, _) = self.without_this_app(id)?;
            picture(&filter, &options(display, area)).and_then(|picture| pixels_of(&picture.0))
        })
    }

    fn watched(&self, display: &Display<AxPoints>, area: Rect<AxPoints>) -> Option<Pixels> {
        let id = id_of(display)?;
        let mut filmed = self.film.lock().unwrap_or_else(PoisonError::into_inner);
        let found = filmed
            .take()
            .filter(|filmed| (filmed.display, filmed.area) == (id, area));
        let filmed = filmed.insert(match found {
            Some(filmed) if filmed.is_without_this_app || filmed.film.is_none() => filmed,
            found => autoreleasepool(|_| {
                let (filter, is_without_this_app) = self.without_this_app(id)?;
                match found {
                    Some(filmed) if !is_without_this_app => Some(filmed),
                    _ => Some(Filmed {
                        display: id,
                        area,
                        film: Film::start(&filter, &options(display, area)),
                        is_without_this_app,
                    }),
                }
            })?,
        });
        let film = filmed.film.as_ref()?;
        film.now(PATIENCE).or_else(|| {
            let window = film.is_silent().then(|| self.window_on(&area))?;
            let frame = window.and_then(|window| self.window_state(&window).frame);
            let mut stills = self.stills.lock().unwrap_or_else(PoisonError::into_inner);
            stills.now((self.scrolls(), frame), || self.pixels(display, area))
        })
    }

    fn rest(&self) {
        let mut filmed = self.film.lock().unwrap_or_else(PoisonError::into_inner);
        // One that the person or macOS stopped is not for another try after the pause.
        let film = filmed.as_ref().and_then(|filmed| filmed.film.as_ref());
        if film.is_some_and(Film::goes_on) {
            *filmed = None;
        }
        let mut stills = self.stills.lock().unwrap_or_else(PoisonError::into_inner);
        stills.forget();
    }

    fn window_on(&self, area: &Rect<AxPoints>) -> Option<WindowRef> {
        front_window(area).map(WindowRef::new)
    }

    fn window_state(&self, window: &WindowRef) -> WindowState<AxPoints> {
        match window.get::<WindowNumber>() {
            Some(window) => Mac.window_state(*window),
            None => WindowState {
                frame: None,
                onscreen: false,
                occluders: Vec::new(),
            },
        }
    }

    fn scrolls(&self) -> u32 {
        CGEventSource::counter_for_event_type(
            CGEventSourceStateID::CombinedSessionState,
            CGEventType::ScrollWheel,
        )
    }

    fn sees_under_the_mark(&self) -> bool {
        true
    }
}

fn id_of(display: &Display<AxPoints>) -> Option<CGDirectDisplayID> {
    let mut displays = displays().into_iter();
    displays.find(|&id| rect(CGDisplayBounds(id)) == display.frame)
}

fn pixels_in_a_point(display: CGDirectDisplayID) -> f64 {
    let mode = CGDisplayCopyDisplayMode(display);
    let size = |of: fn(Option<&CGDisplayMode>) -> usize| of(mode.as_deref()).max(1) as f64;
    size(CGDisplayMode::pixel_width) / size(CGDisplayMode::width)
}

impl MacScreens {
    /// A display with the windows of all the other apps, since the mark and the bar are over what is
    /// looked at. Also whether this one was there to be left out.
    fn without_this_app(
        &self,
        display: CGDirectDisplayID,
    ) -> Option<(Retained<SCContentFilter>, bool)> {
        let mut shareable = self
            .shareable
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let known = shareable.as_ref().and_then(|known| find(known, display));
        // An app with no window yet is not in the list.
        let (display, this) = match known {
            Some((display, Some(this))) => (display, Some(this)),
            _ => find(shareable.insert(ask()?), display)?,
        };
        let is_without = this.is_some();
        let this: Vec<_> = this.into_iter().collect();
        // SAFETY: both come from the same list.
        let filter = unsafe {
            SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::from_retained_slice(&this),
                &NSArray::new(),
            )
        };
        Some((filter, is_without))
    }
}

type Found = (Retained<SCDisplay>, Option<Retained<SCRunningApplication>>);

fn find(shareable: &Shareable, display: CGDirectDisplayID) -> Option<Found> {
    // SAFETY: it only reads a list.
    let displays = unsafe { shareable.0.displays() };
    // SAFETY: the same.
    let apps = unsafe { shareable.0.applications() };
    // SAFETY: the same.
    let display = displays
        .iter()
        .find(|of| unsafe { of.displayID() } == display)?;
    let this = i32::try_from(process::id()).ok()?;
    // SAFETY: the same.
    let this = apps.iter().find(|app| unsafe { app.processID() } == this);
    Some((display, this))
}

fn ask() -> Option<Shareable> {
    let (tell, told) = channel();
    let answer = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: the framework gives an object that lives for this call, or null.
            let content = unsafe { Retained::retain(content) };
            send(&tell, content.map(Shareable), error);
        },
    );
    // SAFETY: the signature of the block is the one in the header.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            false, false, &answer,
        );
    }
    told.recv_timeout(PATIENCE).ok().flatten()
}

fn options(display: &Display<AxPoints>, area: Rect<AxPoints>) -> Retained<SCStreamConfiguration> {
    // SAFETY: a new object, set before anybody else has it.
    let options = unsafe { SCStreamConfiguration::new() };
    let corner = CGPoint::new(area.x - display.frame.x, area.y - display.frame.y);
    let source = CGRect::new(corner, CGSize::new(area.w, area.h));
    // SAFETY: the same.
    unsafe { options.setSourceRect(source) };
    // SAFETY: the same.
    unsafe { options.setWidth((area.w * display.pixels).round() as usize) };
    // SAFETY: the same.
    unsafe { options.setHeight((area.h * display.pixels).round() as usize) };
    // SAFETY: the same.
    unsafe { options.setShowsCursor(false) };
    options
}

fn picture(filter: &SCContentFilter, options: &SCStreamConfiguration) -> Option<Picture> {
    let (tell, told) = channel();
    let answer = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        // SAFETY: the framework gives an image that lives for this call, or null.
        let image = std::ptr::NonNull::new(image).map(|image| unsafe { CFRetained::retain(image) });
        send(&tell, image.map(Picture), error);
    });
    // SAFETY: the signature of the block is the one in the header.
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            filter,
            options,
            Some(&answer),
        );
    }
    told.recv_timeout(PATIENCE).ok().flatten()
}

fn send<T>(tell: &Sender<Option<T>>, answer: Option<T>, error: *mut NSError) {
    // SAFETY: the framework gives an error that lives for this call, or null.
    if let Some(error) = unsafe { error.as_ref() } {
        tracing::debug!(code = error.code(), "the screen was not seen");
    }
    // Nobody waits for it after a while.
    drop(tell.send(answer));
}

/// It comes with blue first, and has nothing of this app in it.
fn pixels_of(image: &CGImage) -> Option<Pixels> {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if CGImage::bits_per_pixel(Some(image)) != 32 {
        return None;
    }
    let data = CGDataProvider::data(CGImage::data_provider(Some(image)).as_deref())?;
    // SAFETY: nobody else has this copy.
    let data = unsafe { data.as_bytes_unchecked() };
    with_red_first(data, CGImage::bytes_per_row(Some(image)), width, height)
}

/// `row` is how many bytes are from one row to the next.
pub(super) fn with_red_first(
    data: &[u8],
    row: usize,
    width: usize,
    height: usize,
) -> Option<Pixels> {
    let mut bytes = Vec::with_capacity(width * height * 4);
    for row in data.chunks(row).take(height) {
        let (row, _) = row.get(..width * 4)?.as_chunks::<4>();
        for &[blue, green, red, _] in row {
            bytes.extend([red, green, blue, u8::MAX]);
        }
    }
    Some(Pixels {
        width,
        height,
        bytes,
    })
}
