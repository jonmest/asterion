//! Other programs (PRG-60, decision 0047). Each one has a thread that starts it, waits until it has
//! ended, and ends what it left running. The outputs and the input are pipes that the reactor reads
//! and writes, so other tasks run meanwhile.

mod child;
mod command;
mod operations;
mod pipes;
mod problems;
mod start;

pub use child::{end_all, end_all_now};
pub use operations::{end_input, read, read_line, run, start, stop, unused, wait, write};
