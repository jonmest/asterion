//! Puts a function that gets a function at the call, if the call says which one it gets (TYP-84).
//!
//! `items.fold(0, fn(sum, item) sum + item)` calls the closure once for each element, through the
//! value that it is. Here, the code of `fold` comes to the place of the call, and the code of the
//! closure to the place where `fold` calls it. What is left is the loop that a person would write.
//! This holds for each function of the library and of the program that is short, calls a function that
//! it gets, and does not call itself.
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
