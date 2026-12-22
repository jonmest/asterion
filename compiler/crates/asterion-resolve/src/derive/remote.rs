//! `deriving (Remote)` for an effect (PRG-20).

pub(crate) mod rules;
pub(crate) mod short;
mod streams;
mod written;

pub(crate) use written::{Origin, Writer, declarations, library_module};
