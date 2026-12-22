//! Lowers the functions that every target has itself: text, characters, and numbers, and the
//! operations of the system effects that the runtime library does.

mod compress;
mod crypto;
mod functions;
mod grpc;
mod numbers;
mod panics;
mod show;
mod show_nested;
mod sqlite;
mod system;
mod tasks;
mod web;

pub(crate) use show::Shown;
pub(crate) use system::{SYSTEM_EFFECTS, runtime as system_runtime};
