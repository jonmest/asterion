//! The licenses of everything that is inside `asterion` and its start programs, which a release has
//! to come with (decision 0040), and the check of the files in this repository that are copies of
//! others.

mod copied;
mod packages;
mod parts;
mod text;

pub(crate) use copied::check;
pub(crate) use parts::write_parts;
pub(crate) use text::write;
