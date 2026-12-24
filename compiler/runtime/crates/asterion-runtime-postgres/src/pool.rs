//! The connections of a program to one database, and what it does with them.

mod care;
mod opening;
mod places;
mod settings;
mod taken;

pub use opening::open;
pub(crate) use places::Pool;
#[cfg(test)]
pub(crate) use settings::Care;
pub(crate) use settings::Settings;
pub(crate) use taken::{Taken, Task, UNLIMITED};
