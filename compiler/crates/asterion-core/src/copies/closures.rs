//! Puts `fold`, and functions of the library like it, at the call, if the call says which function they get and the
//! state can have an array or text in it (EXP-07).
//!
//! `items.fold([], fn(all, item) all.push(item))` calls the closure once for each element. Here, the code of `fold`
//! comes to the place of the call, and the code of the closure to the place where `fold` calls it. What is left is the
//! loop that a person would write, whose array changes in place on every target.
//!
//! The program does the same as before, also in the calls that a panic lists: the places of the code
//! say which calls it was put in place of (MODE-42).

mod callee;
mod found;
mod graft;
mod placed;
mod returns;
mod states;

pub(crate) use graft::loops_of;
