//! Writes programs anew after names of the standard library changed.
//!
//! [`rename`] takes all files of a repository, the table with the old and the new names, and both
//! libraries. It compiles each program with the old library, so it knows what each name stands for: a
//! variable `path` is no module.

mod declared;
mod edits;
mod new_library;
mod places;
mod repository;
mod request;
mod rewrite;
mod sources;
mod table;

pub use repository::rename;
pub use request::{Files, Part, Renamed, Request, Result};
