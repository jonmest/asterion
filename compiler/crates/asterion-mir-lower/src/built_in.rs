//! Lowers the functions that every target has itself: text, characters, and numbers, and the
//! operations of the system effects that the runtime library does.

mod characters;
mod coding;
mod compress;
mod crypto;
mod functions;
mod grpc;
mod numbers;
mod of_tests;
mod panics;
mod sqlite;
mod system;
mod tasks;
mod web;

pub use system::system_operations;
pub(crate) use system::{is_system_effect, runtime as system_runtime};
