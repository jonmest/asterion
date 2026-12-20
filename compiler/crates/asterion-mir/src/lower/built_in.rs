//! Lowers the functions that every target has itself: text, characters, and numbers, and the
//! operations of the system effects that the runtime library does.

mod functions;
mod numbers;
mod panics;
mod system;
mod tasks;
mod web;

pub(crate) use system::{SYSTEM_EFFECTS, runtime as system_runtime};
