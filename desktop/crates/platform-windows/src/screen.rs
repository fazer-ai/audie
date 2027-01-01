//! Reading a part of the screen: the person draws around it, and Windows finds the text in it, on
//! this computer. The picture is never on the disk nor on the clipboard.

use std::sync::Arc;

use audie_platform::{PlatformError, ScreenReader, Selection, picture};

use crate::keys::wait_for_release;
use crate::sys::{self, Windows};

/// Blocks while the person chooses, so it does not belong on the main thread.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsScreenReader;

impl ScreenReader for WindowsScreenReader {
    fn read(
        &mut self,
        is_cancelled: &dyn Fn() -> bool,
        on_chosen: &dyn Fn(),
    ) -> Result<Option<Selection>, PlatformError> {
        // The keys of the shortcut would be for the app in front.
        wait_for_release(&Windows::default());
        let Some(picture) = sys::screen::choose(is_cancelled)? else {
            return Ok(None);
        };
        on_chosen();
        let Some(lines) = sys::picture::lines(&picture, is_cancelled)? else {
            return Ok(None);
        };
        let (text, words) = picture::words_of(&lines);
        if text.is_blank() {
            return Err(PlatformError::NoText);
        }
        let mut selection = Selection::new(text, None);
        if !words.is_empty() {
            selection.picture = Some(Arc::new(picture.with_words(words)));
        }
        Ok(Some(selection))
    }
}
