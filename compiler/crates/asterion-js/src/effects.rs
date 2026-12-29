//! How code with effects runs.

mod built_in;
pub(crate) mod calls;
pub(crate) mod cleanup;
pub(crate) mod handlers;
pub(crate) mod hidden;
pub(crate) mod index;
pub(crate) mod planner;
pub(crate) mod reach;
pub(crate) mod rows;
pub(crate) mod waiting;
pub(crate) mod yields;
