//! Lowers effects: handlers, `handle`, caught failures, variables that clauses share, the stop
//! signal that leaves code (ARC-26), and the handlers of the system for failures.

mod deferred;
mod direct;
mod exits;
mod failures;
mod handle;
mod handlers;
mod keys;
mod marks;
mod own;
mod panics;

pub(crate) use deferred::Target;
pub(crate) use direct::{Direct, can_go_on, id_of, uses};
pub(crate) use exits::{Exit, passed_on};
pub(crate) use failures::Written;
pub(crate) use handle::{LeaveTarget, Left, Resumed, shared_variables};
pub(crate) use keys::{KeyNames, Marked, Texts, mark_argument, mentions, text_of};
pub(crate) use marks::Handled;
pub(crate) use own::{OwnHandler, OwnHandlers, borrowed, look_up};
