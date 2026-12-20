//! Tasks and scopes: how they start, end, wake, and are cancelled (EFF-21, EFF-35, EFF-36,
//! EFF-46).

pub(crate) mod cancel;
mod scope;
mod task;

pub(crate) use super::waking::{suspended, take_turns, wait_for, waits, wake};
pub(crate) use cancel::{cancel_task, time_up};
pub(crate) use scope::{Opening, Phase, Scope, Timeout, caught_now, open};
pub(crate) use task::{
    Cancel, Closure, Code, NewTask, Outcome, Reason, State, Task, ended, finish, let_go, parent_of,
    spawn,
};
