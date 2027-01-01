//! Knows which function a variable of a loop holds, as in a stream or a state machine whose steps give the next one.
//!
//! ```text
//! loop {                                       loop {
//!   result = call closure step(..)               result = call f7(step, ..)
//!   set step = field result.1             =>     ..
//! }                                            }
//! ```
//!
//! Before the code of `f7` is in the loop, nobody can say what `field result.1` is. So this assumes that `step` always
//! holds a function from the same place in the code, and tries it on a copy of the function (`trial.rs`). If every value
//! that the variable gets is such a function then, the assumption was right: it holds at first, and each round in which
//! it holds makes the next value. If one is something else, the copy is thrown away.
//!
//! After that, the other passes keep what the function captured in locals, and nobody makes it any more. What is the same
//! in each round is no variable (`steady.rs`), so the types and functions in it are known as well.

mod sources;
mod steady;
mod trial;

pub(crate) use steady::replace;
pub(crate) use trial::{forget_proof, next};
