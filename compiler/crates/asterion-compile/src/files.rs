//! The files of a program.

mod excerpts;
mod file;
pub(crate) mod module_path;
mod packages;

pub(crate) use excerpts::Added;
pub use excerpts::Excerpt;
pub(crate) use file::{File, Read, one_line};
pub use packages::{Dependency, Origin, Package, Source, Used};
