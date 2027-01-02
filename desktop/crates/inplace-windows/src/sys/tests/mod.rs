//! The calls to Windows, on windows made here. Those are fully transparent and never take the
//! focus, so the tests do not get in the way of who is using the computer. They do not need a
//! desktop that somebody sees.

mod canvas;
mod hidden;
mod panel;
mod screen;
mod text;
mod whole;
