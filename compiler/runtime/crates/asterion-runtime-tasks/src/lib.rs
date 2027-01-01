//! Tasks, scopes, timers, locks, and channels (EFF-21 to EFF-24, EFF-32, EFF-36, EFF-43, EFF-46
//! to EFF-48).
//!
//! Each task runs on a fiber of its own. The scheduler of `async.simulated` runs the tasks that are
//! ready one after the other, on the stack that started it, in a fixed order. The scheduler of
//! `main` has a thread of Tokio for each processor core, and every task that becomes ready goes into
//! the line of one of them, so tasks run at the same time; the first `async.scope` of `main` waits until its body
//! ended. When a task waits, it notes what it waits for, and its fiber is put aside until a
//! scheduler goes on with it, on any thread. A scheduler can run inside a task of another one:
//! then a wait of the outer scheduler puts the inner one aside as a whole.
//!
//! Everything has a number, so that what the program sees does not depend on addresses. Tasks and
//! scopes have locks of their own and are found by their numbers in `registry`; what tasks share
//! beyond them is in one table under a lock (`world`), which is never held while code of the program
//! runs. Starting, running, and ending a task, sends, receives, and the wakes that they cause do not
//! take it: a task, a scope, a channel, and a `Lock` have locks of their own (`cells`, `scopes`). What a value reaches is marked shared
//! when a task of `main` hands it to another task, so that its counts change atomically from then
//! on (the scheme of Lean 4, decision 0027).

#![forbid(unsafe_code)]

mod cells;
mod exports;
mod natives;
mod registry;
mod running;
mod scheduler;
mod scopes;
mod shared;
mod stopping;
mod waiting;
mod world;

pub use debugger::tasks_for_debugger;
pub use exports::{
    ast_async_answer, ast_async_cancel, ast_async_chance, ast_async_channel, ast_async_check,
    ast_async_close, ast_async_elapsed, ast_async_lock, ast_async_locked, ast_async_locked_now,
    ast_async_publish, ast_async_publisher, ast_async_receive, ast_async_scope, ast_async_send,
    ast_async_simulate, ast_async_sleep, ast_async_spawn, ast_async_subscribe,
    ast_async_subscribers, ast_async_timeout, ast_async_try_send, ast_async_wait, ast_with_system,
};
pub use kept::{Answers, Kept, find_kept, keep};
pub use natives::freed;
pub use outside::{Asker, Parked, Work, asker, cancel_task, park};
pub use running::{in_task, running_task};
pub use scheduler::{
    Begun, Stop, Stopped, Threads, begin, begin_for, begin_here, threads_of_main, threads_of_tokio,
};
pub use scopes::{
    Asked, Limit, ast_defer_enter, ast_defer_leave, ast_stop_replaced, defers_now, end_limit,
    limit_of, restore_defers, time_left, to_the_end, without_stop,
};
pub use seen::{Does, Seen, all as all_tasks, all_in_test, count as count_tasks};
pub use stopping::{
    Request, after_writing, ask, asked, calculates, main_ended, main_must_stop, stop_main,
    stop_main_here,
};
pub use turns::{ast_turn_give, ast_turn_new, ast_turn_take};
pub use waiting::deliver::Deliver;

// The names that the parts use from each other.
use natives::{
    Native, channel_from, channel_in, channel_object, id_of, lock_in, lock_object, native, option,
    results, shape, stop_results, task_in, task_object,
};
use running::{
    Clock, Running, Target, answer, cancelled, closure_target, current, current_of, enter,
    hand_fiber_to, innermost, is_innermost_task, leave, look_for, put_aside, suspend,
    suspend_to_receive, system_target, target_of,
};
use scopes::cancel;
use shared::{channels, kept, locking, locks, publishers, turns};
use waiting::{debugger, lines, outside, seen, waking};
use world::{After, Id, Numbered, World, hand_over, with};
