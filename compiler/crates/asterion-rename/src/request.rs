//! What the crate gets and gives.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::result;

/// Only developers use it, so any error text will do (STD-17).
pub type Result<T> = result::Result<T, Box<dyn Error>>;

/// Files by their paths, such as `examples/cart/src/main.ast`.
pub type Files = BTreeMap<String, String>;

/// The folder of the library.
pub(crate) const LIBRARY: &str = "stdlib/src";

/// What is changed, and how.
#[derive(Debug, Clone, Default)]
pub struct Request {
    /// The old and the new names (MOD-42).
    pub table: String,
    /// The old modules whose names change. Empty for all of them.
    pub only: BTreeSet<String>,
    /// The files of the library that the programs are written for, by their paths in its folder.
    pub old: Files,
    /// The files of the library that they get.
    pub new: Files,
    /// The files that can change.
    pub files: Files,
    /// The parts of the repository that change.
    pub parts: BTreeSet<Part>,
}

/// A part of a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The packages, files, documents, and texts in tests.
    Programs,
    /// The files of the library itself, which have to be those of the old library.
    Library,
}

/// What came out of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renamed {
    /// The files that have another text now.
    pub files: Files,
    /// The places that need a person, and the programs that could not be read.
    pub left: Vec<String>,
}
