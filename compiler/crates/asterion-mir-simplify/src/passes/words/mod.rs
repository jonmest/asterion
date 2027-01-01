//! Finds the concrete classes of locals whose class depends on a word of type bits.
//!
//! Generic code says that a local is a number when a bit of a word is 0, or an object when it is 1. The word is
//! built at the call that makes the closure, or copied from the closure before it. When every word that can reach a
//! local gives one kind at the bit that its class asks about, the local has that class here, and objects around it
//! can be taken apart.

mod bits;
mod needed;
mod origins;

pub(crate) use bits::refine;
