//! Waiting: waking tasks, the lines of what tasks wait for and the message when every task waits,
//! work outside of the program that a task waits for, and what every task does now.

pub(crate) mod lines;
pub(crate) mod outside;
pub(crate) mod seen;
pub(crate) mod waking;
