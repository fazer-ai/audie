//! What is on, and how far each animation is. A function of the time it is given: it reads no clock
//! and calls no system.

mod animation;
mod meter;
mod program;

pub(crate) use animation::{Animation, Frame, Moving};
pub(crate) use meter::BARS as METER_BARS;
pub(crate) use program::{Program, Subject};
