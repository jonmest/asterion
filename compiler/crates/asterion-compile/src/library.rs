//! The standard library that programs are compiled with.

mod files;
mod parts;

pub use files::library;
pub use parts::Library;
pub(crate) use parts::Part;
