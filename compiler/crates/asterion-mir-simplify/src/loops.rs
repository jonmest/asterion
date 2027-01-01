//! Loops that fill an array: they get its room first, and those that only hand their elements on to the next loop become
//! one with it (decision 0124).

mod counted;
pub(crate) mod held;
pub(crate) mod join;
pub(crate) mod room;
pub(crate) mod wanted;
