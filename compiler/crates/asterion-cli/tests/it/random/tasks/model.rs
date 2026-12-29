//! What a program does by the words of the specification: tasks take turns, first in, first out, and
//! the clock jumps to the next timer (EFF-24). It is written to be read next to the rules, and shares
//! nothing with the two runtimes.

mod code;
mod scopes;
mod shared;
pub(crate) mod state;
