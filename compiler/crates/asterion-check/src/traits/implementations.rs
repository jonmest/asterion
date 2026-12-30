//! The implementations of traits: which ones there are, and whether each is right.

mod declared;
mod heads;
mod outside;

pub use declared::Implementations;
pub(crate) use declared::check;
