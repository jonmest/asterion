//! What a clause does with its operation: it answers, ends the `handle`, or goes on after a `resume` (EFF-12 to EFF-14).

mod answers;
mod calls;
mod paths;

pub(crate) use answers::{Answered, Answering, Stop};
pub(crate) use calls::{Answer, Impossible, Resume};
