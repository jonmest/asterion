//! Work that several processors share. This is the only place of the compiler that starts threads.

mod queue;
mod share;

pub use share::{Cores, Finished};
