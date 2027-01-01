//! What objects of the runtime library of the native target hold: text, numbers, arrays, lists,
//! records for the answers of system effects, arrays of bytes, and objects of handlers. It builds
//! on the memory of objects and calls nothing above it.

pub mod arrays;
pub mod bytes;
pub mod codes;
pub mod handlers;
pub mod lists;
pub mod maps;
pub mod numbers;
mod orders;
pub mod places;
#[cfg(feature = "regex")]
pub mod regex;
pub mod text;
pub mod values;
