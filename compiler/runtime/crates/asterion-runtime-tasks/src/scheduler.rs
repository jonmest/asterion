//! A scheduler: the tasks that are ready, the timers, and what runs them (EFF-24, EFF-32).
//!
//! A simulation runs its tasks one after the other on the stack that started it, in a fixed order.
//! The scheduler of `main` gives each task that becomes ready to a thread of Tokio, and its first
//! timer to the timers of Tokio; the thread that started it waits until its first task ended.

mod kept_back;
mod run;
mod threads;
mod timers;

pub(crate) use run::{Finish, Place, Scheduler, check_end, line_up, ready, run};
pub use threads::tokio;
pub(crate) use threads::{after, spawn};
pub(crate) use timers::{Timer, TimerKey, real_now, remove_timer, set_timer, set_timer_due, time};
