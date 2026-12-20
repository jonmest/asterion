//! Waiting: waking tasks, the lines of what tasks wait for and the message when every task waits,
//! and work outside of the program that a task waits for.

pub(crate) mod lines;
pub(crate) mod outside;
pub(crate) mod waking;
