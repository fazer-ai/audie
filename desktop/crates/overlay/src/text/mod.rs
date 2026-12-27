//! Text in the fonts of the system, any script, any size.
//!
//! Sizes that come in are in points. What a [`Block`] measures is in pixels, because it is shaped for
//! one scale.

mod block;
mod fonts;

pub(crate) use block::{Block, Limit};
pub(crate) use fonts::Fonts;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextStyle {
    pub size: f32,
    pub line_height: f32,
    pub weight: u16,
}
