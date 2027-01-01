//! Lowers a `handle` with its clauses, the variables that clauses share, the turns that tasks take,
//! and the code that goes on after `resume` or leaves with a stop signal (EFF-12, EFF-33, ARC-26).

mod cells;
mod clauses;
mod later;
mod leaving;
mod rest;
mod turns;

pub(crate) use cells::shared_variables;
pub(crate) use later::Resumed;
pub(crate) use leaving::{LeaveTarget, Left};
