//! Turns Core into JavaScript.

mod code;
mod constants;
mod effects;
mod foreign;
mod keys;
mod marks;
mod module;
mod names;
mod runtime;
mod traits;
mod values;

pub use module::{start, tests};
pub use runtime::{GivesMore, Part, PartError, Parts, runtime};
