//! Lowers `match`, and the loops that `for` makes.

mod counting;
mod loops;
pub(crate) mod matches;
mod walking;

pub(crate) use loops::{Iterations, find_iterations};
