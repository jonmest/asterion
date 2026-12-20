//! Reference counts for MIR (ARC-14): `add_counts` adds `Dup` and `Drop`, with the ways out of a
//! panic inside `catch_panic`, `release_early` moves each `Drop` to the last use of its local, and
//! `make_slip` breaks the counts on purpose, for tests.

mod counts;
mod panics;
mod release;
mod reuse;
mod slip;

pub use counts::add_counts;
pub use release::release_early;
pub use reuse::reuse_in_place;
pub use slip::{Slip, make_slip};
