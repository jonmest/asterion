//! What the steps make of the standard library alone.

mod described;
mod entry;
mod everything;
mod files;
mod prepared;
pub(crate) mod reuse;

pub(crate) use everything::{Found, without};
pub(crate) use files::LibraryFiles;
pub(crate) use prepared::Prepared;
use prepared::Written;
