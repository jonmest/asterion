//! Reference counts for MIR (ARC-14): `add_counts` finds what each function takes over from its callers, and
//! adds `Dup` and `Drop`, with the ways out of a panic inside `catch_panic`. `make_slip` breaks the counts on
//! purpose, for tests.

mod about;
mod classes;
mod conflicts;
mod counts;
mod kept;
mod live;
mod output;
mod panics;
mod slip;
mod takes;
mod walks;

pub use counts::{add_counts, add_counts_but};
pub use slip::{Slip, make_slip};
