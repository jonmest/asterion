//! Puts the code of small functions in the place of their calls (ARC-11), so that the other passes see both sides
//! at once: who makes a value and who opens it, who performs an operation and who handles it.
//!
//! `return` becomes the end of a block with a label. A function that can be stopped leaves its code with a stop
//! signal; in the place of a call, that is a way to the code of the `Stopped` after the call (ARC-26).
//!
//! A function with a loop comes only if it gets a function, a handler, or another object that is known at the call: then
//! each round gets simpler. Otherwise its loop would only share the registers with all of the code around the call.

mod bodies;
mod calls;
mod checks;
mod ends;
mod known;

pub(crate) use bodies::{Bodies, Body, Circle, body_of};
pub(crate) use calls::Inliner;
