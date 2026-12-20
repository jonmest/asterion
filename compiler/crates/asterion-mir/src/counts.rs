//! Adds reference counts and the ways out of a panic, and lets go of values early (ARC-14).

mod add;
mod panics;
mod release;
mod slip;

pub use add::add_counts;
pub use release::release_early;
pub use slip::{Slip, make_slip};
