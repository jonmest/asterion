//! The standard library that programs are compiled with.

mod files;
#[rustfmt::skip]
mod generated;
mod indexes;
mod left_out;
mod looked_at;
mod parts;
mod reached;

pub use files::{library, library_path};
pub(crate) use left_out::LeftOut;
pub use looked_at::{Indexed, LibraryChange};
pub use parts::Library;
pub(crate) use parts::Part;
