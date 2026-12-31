//! Takes a clause that goes on after `resume` apart into two functions (EFF-12).
//!
//! The clause is lowered as a whole first, with two statements where it calls `resume`: one that puts its rest into
//! the list of the `handle`, and one that gives what the code of the `handle` gave. Here the code from the second one
//! on becomes a function of its own, the *rest*, and the clause gives its answer back in its place:
//!
//! ```text
//! clause ask(x)                 clause ask(x)                rest(value, signal, x)
//!   a                             a                            resumed = rested(value, signal)
//!   resumed = resume(x)     =>    add rest {x} to the list      b
//!   b                             return x                     return resumed
//!   return resumed
//! ```
//!
//! On every path `resume` is called at most once and in no loop (EFF-14), so what comes after it is the rest of its
//! block, then what comes after that block, and so on outward. A clause that calls it in several branches has a rest
//! for each. What a rest reads that the clause calculated before goes along: two numbers as they are, and all else
//! in a closure.

mod apart;
mod needs;

pub(crate) use apart::define;
