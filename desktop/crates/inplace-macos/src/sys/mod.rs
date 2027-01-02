//! The calls to macOS, one kind per file. Nothing here decides anything.

mod apps;
mod ax;
mod cover;
mod film;
mod font;
mod layers;
mod painter;
mod screen;
mod typefaces;
mod windows;
mod word_image;

use std::time::Instant;

use crate::host::Host;

pub(crate) use apps::trusted;
#[cfg(test)]
pub(crate) use layers::layers;
pub(crate) use painter::Painter;
pub(crate) use screen::{MacScreens, can_look};
pub(crate) use windows::appearance;
#[cfg(test)]
pub(crate) use word_image::{canvas, draw as draw_word};

/// This Mac.
#[derive(Clone, Copy)]
pub(crate) struct Mac;

impl Host for Mac {
    fn now(&self) -> Instant {
        Instant::now()
    }
}
