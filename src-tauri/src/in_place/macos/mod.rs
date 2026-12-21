//! The in-place highlight on macOS: the anchors recorded as the selection
//! is read, the worker thread that follows the read on Accessibility, and
//! the panel it paints.

pub mod ax;
mod font_guess;
mod panel;
pub mod web;

use std::collections::VecDeque;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::AppHandle;

use super::controller::{Controller, Look, Opened, Paint, Platform, TextSurface};
use super::decide::Capture;
use super::geometry::layout;
use super::palette::Surface;
use super::{InPlaceHighlight, ReadingEvent};
use crate::settings::get_settings;
use crate::timeline::ReadingSegment;

/// How often the worker redraws: the rectangle query costs well under a
/// millisecond, so the word and a scroll are followed at about 30 Hz.
const TICK: Duration = Duration::from_millis(30);

/// How many selection reads are kept to match segments against: the
/// shortcut's and a continuation's or two.
const KEPT_CAPTURES: usize = 4;

/// How one selection was read.
enum CaptureKind {
    Anchored(Box<dyn TextSurface>),
    NoPath,
    Copy,
}

/// Where a selection is, filled once its anchor is found. The anchor is
/// looked up on a thread of its own, so the selection read, which a
/// continuation bounds to a few hundred milliseconds, never waits for it.
type Slot = Arc<(Mutex<Option<CaptureKind>>, Condvar)>;

struct CaptureRecord {
    raw: String,
    kind: Slot,
}

/// How long a segment waits for an anchor still being looked up. The
/// lookup takes a few milliseconds, the segment arrives with the first
/// audio, well after it.
const ANCHOR_WAIT: Duration = Duration::from_millis(500);

fn filled(kind: CaptureKind) -> Slot {
    Arc::new((Mutex::new(Some(kind)), Condvar::new()))
}

/// The kind of a record, waiting up to `ANCHOR_WAIT` for a pending one. An
/// anchor that does not come in time counts as no path.
fn settle(slot: &Slot) -> CaptureKind {
    let (lock, ready) = &**slot;
    let guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let (mut guard, _) = ready
        .wait_timeout_while(guard, ANCHOR_WAIT, |kind| kind.is_none())
        .unwrap_or_else(|p| p.into_inner());
    guard.take().unwrap_or(CaptureKind::NoPath)
}

static CAPTURES: Mutex<VecDeque<CaptureRecord>> = Mutex::new(VecDeque::new());

fn remember(record: CaptureRecord) {
    let mut captures = CAPTURES.lock().unwrap_or_else(|p| p.into_inner());
    if captures.len() == KEPT_CAPTURES {
        captures.pop_front();
    }
    captures.push_back(record);
}

/// The selection `text` was read cleanly from `element`. Records where it
/// is, or that the app gave no way to place it.
///
/// # Safety
/// `element` is a live `AXUIElementRef` (borrowed).
pub unsafe fn record_clean_read(element: *mut std::ffi::c_void, text: &str) {
    let Some(element) = ax::Cf::retain(element) else {
        return;
    };
    let slot: Slot = Arc::new((Mutex::new(None), Condvar::new()));
    remember(CaptureRecord {
        raw: text.to_string(),
        kind: slot.clone(),
    });
    let text = text.to_string();
    let spawned = std::thread::Builder::new()
        .name("in-place-anchor".into())
        .spawn(move || {
            // SAFETY: `element` is retained by the wrapper for as long as
            // the lookup runs.
            let kind = match unsafe { locate(element.as_ptr(), &text) } {
                Some(surface) => CaptureKind::Anchored(surface),
                None => CaptureKind::NoPath,
            };
            let (lock, ready) = &*slot;
            *lock.lock().unwrap_or_else(|p| p.into_inner()) = Some(kind);
            ready.notify_all();
        });
    if let Err(err) = spawned {
        log::warn!("In-place anchor lookup did not start: {err}");
    }
}

/// The app this crate runs in, for the settings the selection read checks.
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Whether the in-place highlight is on in the settings.
fn enabled() -> bool {
    APP.get()
        .is_some_and(|app| get_settings(app).in_place_highlight)
}

/// Where `text`, read cleanly from `element`, is: through WebKit's or the
/// app's own ranges, or by walking a Chromium page's words. A Chromium app
/// gets its complete accessibility mode turned on first, while the highlight
/// is on, so its word rectangles come while the reading starts.
///
/// # Safety
/// `element` is a live `AXUIElementRef` (borrowed).
unsafe fn locate(element: *mut std::ffi::c_void, text: &str) -> Option<Box<dyn TextSurface>> {
    let pid = ax::pid_of(element)?;
    // A selection in a page of a Chromium app. A native text field of the
    // same app (a dialog's field) has no web area and takes the range path
    // below, without turning the mode on.
    if let Some(family) = web::family(pid).filter(|_| web::in_web_area(element)) {
        if !enabled() {
            return None;
        }
        web::request_mode(pid, family);
        wake();
        let surface = web::anchor(element, text, family)?;
        log::debug!("In-place anchor: pid {pid} {family:?} page, by its words");
        return Some(Box::new(surface));
    }
    let anchor = ax::anchor(element, text)?;
    log::debug!(
        "In-place anchor: pid {} window {} {:?} at {}",
        anchor.pid,
        anchor.window_id,
        anchor.path,
        anchor.start
    );
    Some(Box::new(ax::AxSurface::new(anchor)))
}

/// The selection `text` came from the synthetic copy.
pub fn record_copy(text: &str) {
    remember(CaptureRecord {
        raw: text.to_string(),
        kind: filled(CaptureKind::Copy),
    });
}

/// The most recent read whose text renders to the segment's display text.
/// An anchored one is taken (each segment gets its own).
fn take_capture(display: &str) -> Option<CaptureRecord> {
    let mut captures = CAPTURES.lock().unwrap_or_else(|p| p.into_inner());
    let at = captures
        .iter()
        .rposition(|c| crate::text_normalization::normalize_text_for_tts(&c.raw) == display)?;
    captures.remove(at)
}

struct MacPlatform {
    app: AppHandle,
}

impl Platform for MacPlatform {
    fn open(&mut self, segment: &ReadingSegment) -> Opened {
        let Some(record) = take_capture(&segment.display_text) else {
            return Opened {
                capture: Capture::Missing,
                raw: None,
                surface: None,
            };
        };
        match settle(&record.kind) {
            CaptureKind::Anchored(surface) => Opened {
                capture: Capture::Anchored,
                raw: Some(record.raw),
                surface: Some(surface),
            },
            CaptureKind::NoPath => Opened {
                capture: Capture::NoPath,
                raw: Some(record.raw),
                surface: None,
            },
            CaptureKind::Copy => Opened {
                capture: Capture::Copy,
                raw: Some(record.raw),
                surface: None,
            },
        }
    }

    fn look(&self) -> Look {
        let settings = get_settings(&self.app);
        Look {
            enabled: settings.in_place_highlight,
            style: settings.word_highlight_style,
            color: settings.word_highlight_color,
            surface: if ax::dark_appearance() {
                Surface::Dark
            } else {
                Surface::Light
            },
        }
    }

    fn paint(&mut self, paint: Paint) {
        let frame = match paint {
            Paint::Hide => None,
            Paint::Draw {
                sentence,
                tint,
                word,
                text,
                window_id,
            } => layout(&sentence, tint, word, text, ax::main_height()).map(|l| (l, window_id)),
        };
        let _ = self.app.run_on_main_thread(move || {
            if let Some(mtm) = objc2::MainThreadMarker::new() {
                panel::apply(mtm, frame);
            }
        });
    }

    fn in_place_changed(&mut self, read_id: u64, active: bool) {
        log::debug!("In-place highlight: read {read_id} active={active}");
        let _ = tauri_specta::Event::emit(&InPlaceHighlight { read_id, active }, &self.app);
    }
}

/// What the worker gets: a reading event, or a nudge to look at when the
/// accessibility modes it holds are due to be turned off.
enum Message {
    Event(ReadingEvent),
    Wake,
}

static WORKER: OnceLock<Mutex<Sender<Message>>> = OnceLock::new();

/// Starts the worker, so a mode turned on for a reading that never begins
/// is still turned off, and turns those modes off when the app quits or
/// panics.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    worker(app);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        web::release_all(RELEASE_LIMIT);
        previous(info);
    }));
}

/// How long quitting waits for the apps to turn their modes off.
const RELEASE_LIMIT: Duration = Duration::from_millis(500);

/// The app is quitting: turns off the accessibility modes turned on here.
pub fn shutdown() {
    web::release_all(RELEASE_LIMIT);
}

fn send(message: Message) {
    if let Some(sender) = WORKER.get() {
        let _ = sender
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send(message);
    }
}

fn wake() {
    send(Message::Wake);
}

/// Hands a reading event to the worker, started on the first one.
pub fn forward(app: &AppHandle, event: ReadingEvent) {
    worker(app);
    send(Message::Event(event));
}

fn worker(app: &AppHandle) {
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Message>();
        let app = app.clone();
        std::thread::Builder::new()
            .name("in-place-highlight".into())
            .spawn(move || {
                let mut controller = Controller::new(MacPlatform { app });
                let mut next_tick = Instant::now();
                let mut release_at: Option<Instant> = None;
                loop {
                    let now = Instant::now();
                    let wait = if controller.following() {
                        next_tick.saturating_duration_since(now)
                    } else {
                        release_at.map_or(Duration::from_secs(3600), |at| {
                            at.saturating_duration_since(now)
                        })
                    };
                    match rx.recv_timeout(wait) {
                        Ok(Message::Event(event)) => {
                            let now = Instant::now();
                            match event {
                                ReadingEvent::Segment(s) => controller.on_segment(&s),
                                ReadingEvent::Chunk(c) => controller.on_chunk(&c),
                                ReadingEvent::Progress(p) => controller.on_progress(&p, now),
                                ReadingEvent::Ended(e) => {
                                    controller.on_ended(&e);
                                    web::reading_ended();
                                }
                            }
                        }
                        Ok(Message::Wake) | Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    let now = Instant::now();
                    if controller.following() {
                        if now >= next_tick {
                            controller.tick(now);
                            next_tick = now + TICK;
                        }
                    } else {
                        // No reading: the modes turned on for the last one
                        // go off once due.
                        release_at = web::release_due();
                    }
                }
            })
            .expect("spawn the in-place highlight worker");
        Mutex::new(tx)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_waits_for_an_anchor_still_being_looked_up() {
        let slot: Slot = Arc::new((Mutex::new(None), Condvar::new()));
        let filler = slot.clone();
        let lookup = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            let (lock, ready) = &*filler;
            *lock.lock().unwrap() = Some(CaptureKind::Copy);
            ready.notify_all();
        });
        assert!(matches!(settle(&slot), CaptureKind::Copy));
        lookup.join().unwrap();
    }

    #[test]
    fn an_anchor_that_never_comes_counts_as_no_path() {
        let slot: Slot = Arc::new((Mutex::new(None), Condvar::new()));
        let started = Instant::now();
        assert!(matches!(settle(&slot), CaptureKind::NoPath));
        assert!(started.elapsed() >= ANCHOR_WAIT);
    }

    #[test]
    fn a_filled_capture_is_taken_without_waiting() {
        let started = Instant::now();
        assert!(matches!(
            settle(&filled(CaptureKind::Copy)),
            CaptureKind::Copy
        ));
        assert!(started.elapsed() < ANCHOR_WAIT);
    }
}
