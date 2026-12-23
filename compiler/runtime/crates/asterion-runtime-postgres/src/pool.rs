//! The connections of a program to one database, and what it does with them.

mod care;
mod opening;
mod places;
mod settings;
mod taken;

pub use opening::open;
#[cfg(test)]
pub(crate) use places::Pool;
#[cfg(test)]
pub(crate) use settings::{Care, Settings};
