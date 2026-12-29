//! The calls in a body: where each of them is, and which of them start the function again.

mod places;
mod tail;

pub use places::{Inside, Listed, Place, Places, Point};
pub(crate) use places::{Moved, listed};
