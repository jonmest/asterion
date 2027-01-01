//! Finds the objects that never leave their function, for `scalars.rs`.
//!
//! Locals that give each other their values are one group. Its objects can be taken apart if each of them is made in
//! the function, and all that happens to them is that somebody asks for the variant or reads a field.

mod found;
mod types;

pub(crate) use found::find;
pub(crate) use types::{Apart, Emptied, Numbers, Part, Shape};
