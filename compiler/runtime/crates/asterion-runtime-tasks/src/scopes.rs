//! Tasks and scopes: how they start, end, wake, and are cancelled (EFF-21, EFF-35, EFF-36,
//! EFF-46).

pub(crate) mod cancel;
mod deferred;
mod ending;
mod limits;
mod panicked;
mod scope;
mod task;

pub(crate) use super::waking::{
    suspended, suspended_cell, take_turns, take_turns_cell, value_of_ended, wait_for,
    wait_for_alone,
};
pub(crate) use super::waking::{waits, waits_cell, wake};
pub(crate) use cancel::{cancel_task, time_up};
pub use deferred::{
    Asked, ast_defer_enter, ast_defer_leave, ast_stop_replaced, defers_now, restore_defers,
    to_the_end, without_stop,
};
pub use limits::{Limit, end_limit, limit_of, time_left};
pub(crate) use panicked::{is_alive, left_by_panic};
pub(crate) use scope::{Opening, Scope, Timeout, open, open_on_fiber, set_waiting_timers};
pub(crate) use task::{
    Cancel, Closure, Code, Outcome, Reason, State, ended, finish, let_go, spawn,
};
