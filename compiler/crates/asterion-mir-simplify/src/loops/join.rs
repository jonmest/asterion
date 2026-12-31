//! Joins loops that hand their elements on in an array (decision 0124), as `numbers.map(f).filter(g).sum()` does: the
//! array begins empty, one loop only adds to it, and the next one only reads it from its first element to its last.
//! Then the code of the second loop goes to where the first one adds, and the array goes away.
//!
//! No pass knows a function of the library. It knows arrays and loops.
//!
//! **What a program does stays the same.** Before, all of the first loop ran, and then all of the second. Now they take
//! turns. So only loops are joined that nobody can watch: they calculate, read values, and change variables that the
//! other one does not touch. They call no function.
//!
//! **Panics are the exception**, because `n * 2` can panic. If both loops can, the first panic of the joined loop may
//! not be the one that the program had. So the joined loop never says that it panics. It jumps out, and the loops run
//! again from the start as they were:
//!
//! ```text
//! 'done {
//!   'again {
//!     the joined loop, in which each panic is `break 'again`
//!     break 'done
//!   }
//!   the loops as they were
//! }
//! ```
//!
//! **If the second loop leaves early**, the first one could still panic later. Then the rest of the first one runs
//! before the way out, without the array.
//!
//! **An array that would be too large** is a panic (TYP-60), also if it goes away. So a loop of which nobody knows that
//! its array fits counts its elements.

mod again;
mod given;
pub(crate) mod lengths;
mod limits;
mod merge;
mod pass;
mod quiet;
mod region;
mod scan;
mod sink;
mod stage;

pub(crate) use pass::{Chains, join};
