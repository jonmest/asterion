//! Lowers Core to MIR.

mod arrays;
mod built_in;
mod calls;
mod context;
mod control;
mod effects;
mod evidence;
mod expressions;
mod function;
mod program;
mod statics;
mod types;

pub use program::lower;
