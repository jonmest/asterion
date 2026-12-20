//! Lowers effects: handlers, `handle`, `try`, variables that clauses share, the stop signal that leaves code (ARC-26), and the handlers of
//! the system for failures.

mod deferred;
mod exits;
mod failures;
mod handle;
mod handlers;
mod keys;

pub(crate) use deferred::Target;
pub(crate) use exits::{Exit, passed_on};
pub(crate) use failures::Written;
pub(crate) use handle::{LeaveTarget, Left, Resumed, shared_variables};
pub(crate) use keys::{Marked, Texts, direct_row, mark_argument, mark_text, mentions, text_of};
