//! The standard library that programs are compiled with.

mod files;
mod pages;
mod parts;
mod reached;

pub use files::library;
pub use parts::Library;
pub(crate) use parts::Part;
