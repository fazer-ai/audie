//! The word highlight of `audie-inplace` on Windows 10 and 11.
//!
//! [`start`] opens the panel and gives a [`Highlight`], which looks for each selection by UI
//! Automation and follows its reading. Everything that decides is written against the traits in
//! `host` and is tested on every system. The calls to Windows are in `sys`.
//!
//! The text that is read never comes from here: many apps answer that nothing is selected while a
//! copy gives the text. This crate only finds where a text that is known already is.
//!
//! | Where the text is | What happens |
//! | --- | --- |
//! | Chrome, Edge, Electron | works, up to a second after the first time a page is asked |
//! | Firefox | works, except for what was selected before it was asked for the first time |
//! | Notepad, WPF, consoles, old edit controls | works |
//! | the editor of VS Code, a PDF in Edge, LibreOffice | says nothing of use: the text is shown elsewhere |
//! | a program run as administrator | does not answer |
//! | Word, Acrobat | not known |
//!
//! Nothing is turned on in other apps, so there is nothing to undo there. Chromium starts describing
//! its pages when it is first asked, by any program, and has no way to be told to stop. That is why a
//! highlight that is off asks nothing.
#![cfg(any(target_os = "windows", test))]
#![cfg_attr(
    not(target_os = "windows"),
    allow(
        dead_code,
        reason = "what decides is only tested there, and the calls are missing"
    )
)]

mod align;
mod face;
mod host;
mod locate;
mod orders;
mod sheet;
mod stacking;
mod surface;
#[cfg(target_os = "windows")]
mod sys;
#[cfg(test)]
mod tests;
mod tone;
mod walk;

#[cfg(target_os = "windows")]
mod highlight;
#[cfg(target_os = "windows")]
pub use highlight::{Highlight, Space, capability, start};
