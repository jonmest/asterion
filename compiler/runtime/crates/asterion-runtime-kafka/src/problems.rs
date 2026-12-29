//! What went wrong with Kafka, in the variants of the program and in words that say what to do.

pub(crate) mod codes;
mod reasons;
mod variants;

pub(crate) use reasons::{Hope, Reason};
pub(crate) use variants::{Damage, Fate, Problem, Sent};
