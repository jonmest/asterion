//! Lowers effects: handlers, `handle`, `try`, variables that clauses share, the stop signal that leaves code (ARC-26), and the handlers of
//! the system for failures.

mod cells;
mod clauses;
mod deferred;
mod exits;
mod failures;
mod handlers;
mod keys;
mod later;
mod rows;
mod show;
mod system;
mod texts;
mod turns;

pub(crate) use cells::shared_variables;
pub(crate) use deferred::Target;
pub(crate) use exits::{Exit, passed_on};
pub(crate) use failures::Written;
pub(crate) use keys::text_of;
pub(crate) use later::{LeaveTarget, Left, Resumed};
pub(crate) use rows::{Marked, mark_argument, mark_text};
pub(crate) use show::Shown;
pub(crate) use system::{SYSTEM_EFFECTS, runtime as system_runtime};
pub(crate) use texts::{Texts, mentions};
