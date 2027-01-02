//! What is on a part of the screen all the time. macOS counts each picture of the screen that an app
//! takes, and tells the person the count once a month. A film is counted once.
#![allow(
    unsafe_code,
    reason = "ScreenCaptureKit is generated without safety notes"
)]

use std::slice;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use audie_inplace::picture::Pixels;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread as _, DefinedClass as _, define_class, msg_send};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelFormatType_32BGRA, kCVReturnSuccess,
};
use objc2_foundation::{NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCStream, SCStreamConfiguration, SCStreamDelegate, SCStreamOutput,
    SCStreamOutputType,
};

use super::screen::with_red_first;

/// At most this many pictures in a second. There is a new one only when something changed.
const PER_SECOND: i32 = 30;

/// It says something for each of them, with a picture or with none when nothing changed, and takes up to
/// 400 ms when a Mac is slow to draw. After this long without a word, what it showed may not be there:
/// macOS 15 may say nothing of a change until the next one.
const SILENCE: Duration = Duration::from_millis(500);

/// At most this many pictures are taken in a reading while the film says nothing. Each one is counted.
const STILLS: usize = 4;

/// The pictures taken while the film says nothing, each for as long as [`SILENCE`] and for what it was
/// taken `under`. After the last one nothing is known.
pub(super) struct Stills<K> {
    taken: usize,
    last: Option<(Instant, K, Option<Pixels>)>,
}

impl<K> Default for Stills<K> {
    fn default() -> Self {
        Self {
            taken: 0,
            last: None,
        }
    }
}

impl<K: PartialEq> Stills<K> {
    pub(super) fn now(
        &mut self,
        under: K,
        take: impl FnOnce() -> Option<Pixels>,
    ) -> Option<Pixels> {
        if (self.last.as_ref()).is_none_or(|(at, ..)| at.elapsed() >= SILENCE) {
            if self.taken == STILLS {
                return None;
            }
            self.taken += 1;
            self.last = Some((Instant::now(), under, take()));
            return self.last.as_ref()?.2.clone();
        }
        let (_, was_under, pixels) = self.last.as_ref()?;
        pixels.clone().filter(|_| *was_under == under)
    }

    /// Lets go of the last one, which still counts.
    pub(super) fn forget(&mut self) {
        self.last = None;
    }
}

/// What the film shows now.
#[derive(Default)]
struct Shown {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    pixels: Option<Pixels>,
    last_word: Option<Instant>,
    is_over: bool,
}

define_class!(
    // SAFETY: NSObject asks nothing of a subclass, and this one does not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "FazerAiAudieFilm"]
    #[ivars = Arc<Shown>]
    struct Viewer;

    // SAFETY: NSObject implements it.
    unsafe impl NSObjectProtocol for Viewer {}

    // SAFETY: the signature is the one of the protocol.
    unsafe impl SCStreamOutput for Viewer {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn did_output(&self, _: &SCStream, sample: &CMSampleBuffer, _: SCStreamOutputType) {
            // SAFETY: it only reads the sample. One that says that nothing changed has no picture.
            let image = unsafe { sample.image_buffer() };
            let pixels = image.map(|image| pixels_of(&image));
            self.ivars().came(pixels);
        }
    }

    // SAFETY: the signature is the one of the protocol.
    unsafe impl SCStreamDelegate for Viewer {
        #[unsafe(method(stream:didStopWithError:))]
        fn did_stop(&self, _: &SCStream, error: &NSError) {
            self.ivars().stop(error);
        }
    }
);

impl Viewer {
    fn new(shown: Arc<Shown>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(shown);
        // SAFETY: the `init` of NSObject, on an object just allocated.
        unsafe { msg_send![super(this), init] }
    }
}

impl Shown {
    /// Something came: a picture, or the word that nothing changed.
    fn came(&self, pixels: Option<Option<Pixels>>) {
        self.change(|state| {
            state.last_word = Some(Instant::now());
            if let Some(pixels) = pixels {
                state.pixels = pixels;
            }
        });
    }

    fn now(&self, patience: Duration) -> Option<Pixels> {
        let until = Instant::now() + patience;
        let mut state = (self.state.lock()).unwrap_or_else(PoisonError::into_inner);
        while state.pixels.is_none() && !state.is_over {
            let left = until.checked_duration_since(Instant::now())?;
            (state, _) =
                (self.changed.wait_timeout(state, left)).unwrap_or_else(PoisonError::into_inner);
        }
        let is_silent = state.last_word.is_none_or(|at| at.elapsed() > SILENCE);
        state
            .pixels
            .clone()
            .filter(|_| !state.is_over && !is_silent)
    }

    /// It goes on, and said nothing for a while.
    fn is_silent(&self) -> bool {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        !state.is_over && state.last_word.is_some_and(|at| at.elapsed() > SILENCE)
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner));
        self.changed.notify_all();
    }

    fn stop(&self, error: &NSError) {
        tracing::debug!(code = error.code(), "the film of the screen stopped");
        self.change(|state| state.is_over = true);
    }
}

pub(super) struct Film {
    stream: Retained<SCStream>,
    /// The stream does not keep it.
    _viewer: Retained<Viewer>,
    shown: Arc<Shown>,
}

#[allow(clippy::non_send_fields_in_send_ty, reason = "see below")]
// SAFETY: a stream takes calls on any thread, and the viewer has only what is behind a lock.
unsafe impl Send for Film {}

impl Film {
    pub(super) fn start(filter: &SCContentFilter, options: &SCStreamConfiguration) -> Option<Self> {
        // SAFETY: nobody else has the options.
        unsafe { options.setPixelFormat(kCVPixelFormatType_32BGRA) };
        // SAFETY: it only makes a value.
        let between = unsafe { CMTime::new(1, PER_SECOND) };
        // SAFETY: the same as the first.
        unsafe { options.setMinimumFrameInterval(between) };
        let shown = Arc::new(Shown::default());
        let viewer = Viewer::new(Arc::clone(&shown));
        // SAFETY: the stream is stopped before the delegate goes.
        let stream = unsafe {
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                filter,
                options,
                Some(ProtocolObject::from_ref(&*viewer)),
            )
        };
        let queue = DispatchQueue::new("ai.fazer.audie.film", None);
        // SAFETY: the viewer takes calls on any thread.
        unsafe {
            stream.addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*viewer),
                SCStreamOutputType::Screen,
                Some(&queue),
            )
        }
        .inspect_err(|error| shown.stop(error))
        .ok()?;
        let failed = Arc::clone(&shown);
        let started = block2::RcBlock::new(move |error: *mut NSError| {
            // SAFETY: the framework gives an error that lives for this call, or null.
            if let Some(error) = unsafe { error.as_ref() } {
                failed.stop(error);
            }
        });
        // SAFETY: the signature of the block is the one in the header.
        unsafe { stream.startCaptureWithCompletionHandler(Some(&started)) };
        Some(Self {
            stream,
            _viewer: viewer,
            shown,
        })
    }

    /// The last picture. Waits for the first one, and there is none after the film stopped.
    pub(super) fn now(&self, patience: Duration) -> Option<Pixels> {
        self.shown.now(patience)
    }

    pub(super) fn is_silent(&self) -> bool {
        self.shown.is_silent()
    }

    pub(super) fn goes_on(&self) -> bool {
        let state = self.shown.state.lock();
        !state.unwrap_or_else(PoisonError::into_inner).is_over
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        // SAFETY: with no block there is nothing to call back. One that already stopped stays so.
        unsafe { self.stream.stopCaptureWithCompletionHandler(None) };
    }
}

/// It comes with blue first, and has nothing of this app in it.
fn pixels_of(image: &CVPixelBuffer) -> Option<Pixels> {
    if CVPixelBufferGetPixelFormatType(image) != kCVPixelFormatType_32BGRA {
        return None;
    }
    let only_read = CVPixelBufferLockFlags::ReadOnly;
    // SAFETY: it is unlocked below, with the same flags.
    if unsafe { CVPixelBufferLockBaseAddress(image, only_read) } != kCVReturnSuccess {
        return None;
    }
    let (width, height) = (CVPixelBufferGetWidth(image), CVPixelBufferGetHeight(image));
    let row = CVPixelBufferGetBytesPerRow(image);
    let first = CVPixelBufferGetBaseAddress(image).cast::<u8>();
    let pixels = (!first.is_null()).then(|| {
        // SAFETY: while it is locked there are this many rows of this many bytes there.
        let bytes = unsafe { slice::from_raw_parts(first, row * height) };
        with_red_first(bytes, row, width, height)
    });
    // SAFETY: it was locked above, and nothing of it is used after this.
    let _unlocked = unsafe { CVPixelBufferUnlockBaseAddress(image, only_read) };
    pixels?
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    fn white() -> Option<Option<Pixels>> {
        Some(white_still())
    }

    fn white_still() -> Option<Pixels> {
        with_red_first(&[255; 4], 4, 1, 1)
    }

    #[test]
    fn a_silent_film_leaves_a_few_pictures_and_then_nothing() {
        let (mut stills, mut taken) = (Stills::default(), 0);
        for wanted in 1..=STILLS {
            for _ in 0..2 {
                let seen = stills.now(0, || {
                    taken += 1;
                    white_still()
                });
                assert!(seen.is_some());
                assert_eq!(taken, wanted, "each one is for a while");
            }
            thread::sleep(SILENCE);
        }
        assert!(stills.now(0, white_still).is_none(), "the last one is old");
    }

    #[test]
    fn a_picture_says_nothing_after_a_scroll_or_a_window_that_moved() {
        let mut stills = Stills::default();
        assert!(stills.now(0, white_still).is_some());
        assert!(stills.now(1, white_still).is_none());
        thread::sleep(SILENCE);
        assert!(stills.now(1, white_still).is_some());
    }

    #[test]
    fn a_rest_lets_go_of_the_last_picture_and_gives_no_other() {
        let mut stills = Stills::default();
        for _ in 1..=STILLS {
            assert!(stills.now(0, white_still).is_some());
            stills.forget();
            assert!(stills.last.is_none());
        }
        assert!(stills.now(0, white_still).is_none());
    }

    #[test]
    fn only_a_film_that_was_seen_and_goes_on_is_silent() {
        let shown = Shown::default();
        assert!(!shown.is_silent());
        shown.came(white());
        assert!(!shown.is_silent());
        thread::sleep(SILENCE);
        assert!(shown.is_silent());
        shown.change(|state| state.is_over = true);
        assert!(!shown.is_silent());
    }

    #[test]
    fn a_film_shows_the_last_picture_for_as_long_as_it_says_something() {
        let shown = Shown::default();
        assert!(shown.now(Duration::ZERO).is_none());
        shown.came(white());
        assert!(shown.now(Duration::ZERO).is_some());
        thread::sleep(SILENCE);
        assert!(shown.now(Duration::ZERO).is_none());
        shown.came(None);
        assert!(shown.now(Duration::ZERO).is_some());
        shown.change(|state| state.is_over = true);
        assert!(shown.now(Duration::ZERO).is_none());
    }
}
