//! Lowers `match`, and the loops that `for` makes.

mod adaptors;
mod counting;
mod loops;
mod maps;
pub(crate) mod matches;
mod walking;

pub(crate) use loops::{Iterations, find_iterations};
