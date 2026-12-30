//! Follows the values from outside through the code of one function, in the order in which it runs, with
//! what the comparisons on the way say about them (TYP-65).

mod calls;
mod control;
mod follow;
mod judge;
mod operators;
mod patterns;
mod summary;

pub(crate) use calls::passed;
pub(crate) use follow::{Code, Walk};
pub(crate) use judge::Needs;
