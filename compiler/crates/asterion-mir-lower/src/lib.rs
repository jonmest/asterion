//! Lowers Core to MIR.

mod built_in;
mod code;
mod context;
mod control;
mod effects;
mod evidence;
mod problem;
mod program;
mod statics;
mod type_words;
mod types;

pub use built_in::system_operations;
pub use code::names::Paths;
pub use problem::{Feature, FlatKey, Problem};
pub use program::{lower, lower_for_debugger, lower_with_standard};
pub use type_words::closing::{closing_types, native_types};
