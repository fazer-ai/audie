//! The text of a picture, with PP-OCRv5 over ONNX Runtime. One network finds the lines and another
//! reads each of them. What is between the two, and the order of the lines, is here.
//!
//! The app uses [`read_apart`], which runs all of it in a process of its own.

mod bullet;
mod digits;
mod lines;
mod networks;
mod order;
mod picture;
mod reader;
mod underline;
mod worker;

pub use networks::OcrError;
pub use picture::Picture;
pub use reader::Reader;
pub use worker::{read_apart, serve};
