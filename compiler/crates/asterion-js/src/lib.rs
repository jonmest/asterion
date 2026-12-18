//! Turns Core into JavaScript.

mod code;
mod effects;
mod foreign;
mod keys;
mod module;
mod names;
mod traits;
mod values;

pub use module::{runtime, start, tests};
