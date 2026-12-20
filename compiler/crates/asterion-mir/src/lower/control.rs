//! Lowers `match`, and the loops that `for` makes.

mod counting;
mod loops;
pub(crate) mod matches;

pub(crate) use loops::{Iterations, find_iterations};
