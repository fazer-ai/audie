//! The in-place highlight on macOS: the anchors recorded as the selection
//! is read, the worker thread that follows the read on Accessibility, and
//! the panel it paints.

pub mod ax;
mod panel;

use std::collections::VecDeque;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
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
    Anchored(ax::Anchor),
    NoPath,
    Copy,
}

struct CaptureRecord {
    raw: String,
    kind: CaptureKind,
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
    let kind = match ax::anchor(element, text) {
        Some(anchor) => {
            log::debug!(
                "In-place anchor: pid {} window {} {:?} at {}",
                anchor.pid,
                anchor.window_id,
                anchor.path,
                anchor.start
            );
            CaptureKind::Anchored(anchor)
        }
        None => CaptureKind::NoPath,
    };
    remember(CaptureRecord {
        raw: text.to_string(),
        kind,
    });
}

/// The selection `text` came from the synthetic copy.
pub fn record_copy(text: &str) {
    remember(CaptureRecord {
        raw: text.to_string(),
        kind: CaptureKind::Copy,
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
        match record.kind {
            CaptureKind::Anchored(anchor) => Opened {
                capture: Capture::Anchored,
                raw: Some(record.raw),
                surface: Some(Box::new(ax::AxSurface::new(anchor)) as Box<dyn TextSurface>),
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
                window_id,
            } => layout(&sentence, Some(tint), word, ax::main_height()).map(|l| (l, window_id)),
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

static WORKER: OnceLock<Mutex<Sender<ReadingEvent>>> = OnceLock::new();

/// Hands a reading event to the worker, started on the first one.
pub fn forward(app: &AppHandle, event: ReadingEvent) {
    let sender = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<ReadingEvent>();
        let app = app.clone();
        std::thread::Builder::new()
            .name("in-place-highlight".into())
            .spawn(move || {
                let mut controller = Controller::new(MacPlatform { app });
                let mut next_tick = Instant::now();
                loop {
                    let wait = if controller.following() {
                        next_tick.saturating_duration_since(Instant::now())
                    } else {
                        Duration::from_secs(3600)
                    };
                    match rx.recv_timeout(wait) {
                        Ok(event) => {
                            let now = Instant::now();
                            match event {
                                ReadingEvent::Segment(s) => controller.on_segment(&s),
                                ReadingEvent::Chunk(c) => controller.on_chunk(&c),
                                ReadingEvent::Progress(p) => controller.on_progress(&p, now),
                                ReadingEvent::Ended(e) => controller.on_ended(&e),
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    let now = Instant::now();
                    if controller.following() && now >= next_tick {
                        controller.tick(now);
                        next_tick = now + TICK;
                    }
                }
            })
            .expect("spawn the in-place highlight worker");
        Mutex::new(tx)
    });
    let _ = sender.lock().unwrap_or_else(|p| p.into_inner()).send(event);
}
