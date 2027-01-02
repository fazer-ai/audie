//! Reading a part of the screen: GNOME gives a picture of all of it, the person draws around the
//! text, and whoever finds the text gets only that part.
//!
//! The picture comes as a file in the pictures of the person. It is read and deleted before
//! anything else happens, and the clipboard is not used.

pub(crate) mod pixels;
pub(crate) mod refusal;
pub(crate) mod shot;
#[cfg(test)]
mod tests;

use audie_platform::area::Area;
use audie_platform::picture::{self, Line};
use audie_platform::{PlatformError, ScreenReader, Selection};

pub use shot::Picture;

/// Finds the lines of text in a picture. `None` when it was cancelled.
pub type FindLines =
    Box<dyn FnMut(&Picture, &dyn Fn() -> bool) -> Result<Option<Vec<Line>>, PlatformError> + Send>;

/// The desktop, as reading the screen needs it. Both give `None` when the person gives up.
pub(crate) trait Screen {
    fn picture(&self, is_cancelled: &dyn Fn() -> bool) -> Result<Option<Picture>, PlatformError>;
    /// In points of the picture.
    fn choose(
        &self,
        on: &Picture,
        is_cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Area>, PlatformError>;
}

pub(crate) struct Reader<S> {
    screen: S,
    find: FindLines,
}

impl<S> Reader<S> {
    pub(crate) fn new(screen: S, find: FindLines) -> Self {
        Self { screen, find }
    }
}

impl<S: Screen + Send> ScreenReader for Reader<S> {
    fn read(
        &mut self,
        is_cancelled: &dyn Fn() -> bool,
        on_chosen: &dyn Fn(),
    ) -> Result<Option<Selection>, PlatformError> {
        let Some(whole) = self.screen.picture(is_cancelled)? else {
            return Ok(None);
        };
        let Some(area) = self.screen.choose(&whole, is_cancelled)? else {
            return Ok(None);
        };
        on_chosen();
        let part = whole.cut(area).ok_or_else(|| PlatformError::Failed {
            detail: "the area is out of the picture".to_owned(),
        })?;
        drop(whole);
        let Some(lines) = (self.find)(&part, is_cancelled)? else {
            return Ok(None);
        };
        let text = picture::text_of(&lines);
        if text.is_blank() {
            return Err(PlatformError::NoText);
        }
        Ok(Some(Selection::new(text, None)))
    }
}
