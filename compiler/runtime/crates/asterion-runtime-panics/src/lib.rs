//! Panics and failures of programs of the native target: how they end the program, how
//! `catch_panic` leaves the code that panicked, and standard output, which has to be written out
//! before the program ends.

pub mod caught;
pub mod console;
pub mod failure;
