//! The small bar shown over the other apps while audie listens or reads.
//!
//! It is drawn here, on the CPU, into a [`Picture`], so it looks the same on every system and can be
//! tested without a screen. A system only provides the [`BarWindow`] that puts the picture up and
//! tells what the pointer does on it.
//!
//! ```
//! use audie_overlay::{Action, Bar, BarWindow, Look, PointerSender, View};
//!
//! fn start(
//!     open: impl FnOnce(PointerSender) -> Box<dyn BarWindow>,
//!     act: impl FnMut(Action) + Send + 'static,
//! ) -> std::io::Result<Bar> {
//!     let (pointer, events) = audie_overlay::pointer();
//!     let bar = Bar::start(open(pointer), events, Look::default(), act)?;
//!     bar.show(View::Listening { hands_free: false, hint: None });
//!     Ok(bar)
//! }
//! ```
//!
//! Every sentence comes from the caller. A click only asks for an [`Action`]: what is shown changes
//! when the caller says so.
//!
//! Inside, [`Bar`] talks to a thread of its own, which owns a `Show`. That one keeps the `Stage`
//! (what is on, and how far each animation is, as a function of the time it is given), lays the view
//! out once (`content`) and draws it again only when the frame is not the one already up (`draw`).

mod bar;
mod content;
mod draw;
mod motion;
mod show;
mod stage;
mod text;
mod theme;
mod view;
mod window;

pub use bar::{Bar, PointerEvents, PointerSender, pointer};
pub use view::{Action, Look, Names, Notice, Passage, Tone, View, Words};
pub use window::{Area, BarWindow, Control, Picture, PointerEvent, Side, Spot};
