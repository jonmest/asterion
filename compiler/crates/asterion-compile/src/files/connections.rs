//! The file that connects the two sides of an API: what `asterion api write` makes from an effect
//! and its `api` (PRG-25), and whether the one that is there is still that (PRG-27).
//!
//! `declared` reads the effect, `written` writes the file, and `old` compares it. All three see only the
//! code of one file and no types, so they also work while the package does not compile.

pub(crate) mod declared;
mod made;
mod old;
mod problem;
mod written;

pub use made::{Connection, MADE};
pub(crate) use made::{MadeFiles, made_files, of_files};
