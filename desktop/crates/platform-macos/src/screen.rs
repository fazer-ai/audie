//! Reading a part of the screen: macOS lets the person choose it, as in its own screenshots, and finds
//! the text in the picture, on this Mac.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use audie_platform::picture::{self, Picture, Word};
use audie_platform::{PlatformError, ScreenReader, Selection};

use crate::keys::wait_for_release;
use crate::sys::picture::lines;
use crate::sys::{Mac, screen};

/// How soon a stop is noticed.
const LOOK: Duration = Duration::from_millis(30);
/// Two words, only to have them found.
const TWO_WORDS: &[u8] = include_bytes!("warm-up.png");

/// Blocks while the person chooses, so it does not belong on the main thread.
#[derive(Debug, Clone, Copy, Default)]
pub struct MacScreenReader;

impl MacScreenReader {
    /// The first time in each app, and after each update of macOS, finding text waits for macOS to
    /// get its models ready, which was 45 seconds on a busy Mac. This goes through that wait ahead,
    /// in the background.
    pub fn warm_up() {
        let started = thread::Builder::new()
            .name("screen-warm-up".to_owned())
            .spawn(|| {
                let start = Instant::now();
                let found = Self::text_in(TWO_WORDS).map(drop);
                tracing::info!(took = ?start.elapsed(), ?found, "ready to read pictures");
            });
        if let Err(error) = started {
            tracing::warn!(%error, "nothing got ready to read pictures");
        }
    }

    /// What is written in a PNG, and the picture to find it on the screen by.
    pub fn text_in(png: &[u8]) -> Result<Selection, PlatformError> {
        let (text, words) = picture::words_of(&lines(png)?);
        if text.is_blank() {
            return Err(PlatformError::NoText);
        }
        let mut selection = Selection::new(text, None);
        if !words.is_empty() {
            selection.picture = decoded(png, words).map(Arc::new);
        }
        Ok(selection)
    }
}

/// `None` when it cannot be read here: nothing is marked on the screen then.
fn decoded(png: &[u8], words: Vec<Word>) -> Option<Picture> {
    let mut decoder = png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    pixels.truncate(info.buffer_size());
    Some(Picture {
        width: info.width as usize,
        height: info.height as usize,
        pixels,
        words,
    })
}

impl ScreenReader for MacScreenReader {
    fn read(
        &mut self,
        is_cancelled: &dyn Fn() -> bool,
        on_chosen: &dyn Fn(),
    ) -> Result<Option<Selection>, PlatformError> {
        // Without it the picture has the desktop and none of the windows.
        if !screen::is_allowed() {
            return Err(PlatformError::ScreenNotAllowed);
        }
        // With Control down the system puts the picture on the clipboard, and not where it is read from.
        wait_for_release(&Mac);
        let Some(png) = screen::choose(is_cancelled)? else {
            return Ok(None);
        };
        on_chosen();
        // Nothing stops macOS halfway, so a stop leaves it behind.
        let (tell, text) = channel();
        thread::Builder::new()
            .name("screen-text".to_owned())
            .spawn(move || drop(tell.send(Self::text_in(&png))))
            .map_err(|error| PlatformError::Failed {
                detail: format!("no thread to read the picture: {error}"),
            })?;
        loop {
            match text.recv_timeout(LOOK) {
                Ok(text) => return text.map(Some),
                Err(RecvTimeoutError::Timeout) if is_cancelled() => return Ok(None),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(PlatformError::Failed {
                        detail: "the picture was not read".to_owned(),
                    });
                }
            }
        }
    }
}
