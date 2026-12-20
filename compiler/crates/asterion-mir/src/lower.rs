//! Lowers Core to MIR.

mod built_in;
mod code;
mod context;
mod control;
mod effects;
mod evidence;
mod program;
mod statics;
mod types;

pub use program::lower;
