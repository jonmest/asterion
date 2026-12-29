//! Tasks that a panic left outside of `catch_panic`, whose message is written already: the panic goes
//! from scope to scope, and in each one the other tasks run their deferred code, until the first
//! task of the program has ended (EFF-35).
//!
//! The code that panicked is never gone on with, and neither is the code that waits for a scope
//! that a panic ends: compiled code outside of tests cannot be left by a panic (decision 0029).

use std::sync::Arc;

use asterion_abi::PANICKED;
use asterion_runtime_objects::pair::Pair;

use super::super::cells::Cell;
use super::super::{Id, World, locks, registry, scheduler, turns, with};
use super::task::{Outcome, State, finish_one};

/// The code of a task was left by a panic.
pub(crate) fn left_by_panic(task: &Arc<Cell>) {
    with(|world| end(world, Some(Arc::clone(task))));
}

/// Ends a task as one that panicked, and then the one that waits for its scope, if that ended, and so
/// on outward. What they hold goes to other tasks only after they were cancelled, so that those do not
/// start anything new with it. This is a loop, because scopes can be nested more deeply than a thread
/// has room for calls.
pub(super) fn end(world: &mut World, task: Option<Arc<Cell>>) {
    let panicked = Pair {
        value: 0,
        status: PANICKED,
    };
    let mut ended = Vec::new();
    let mut next = task;
    while let Some(task) = next {
        next = finish_one(world, &task, Outcome::Failed(panicked));
        ended.push(task);
    }
    for task in ended.iter().rev() {
        locks::release_all(world, task.id);
        turns::pass_all_on(world, task.id);
        if task.scope.is_none() {
            scheduler::check_end(world, task.scheduler);
        }
    }
}

/// Whether a task has not ended.
pub(crate) fn is_alive(task: Id) -> bool {
    registry::task(task).is_some_and(|task| !matches!(task.hot().state, State::Done))
}
