//! The changes that a file needs, from what the compiler knows about each name in it.

mod file;
mod imports;
mod names;
#[cfg(test)]
mod tests;

pub(crate) use file::{Renaming, Trees, changes};
