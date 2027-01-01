//! The `async.timeout`s around a task: the time that is left of them, for work outside of the program
//! that tells others how long it may take (PRG-75), and ending one before its time, because what it
//! works on is not the program's any more (PRG-131).

use std::time::Duration;

use super::super::running::running_cell;
use super::super::{Clock, Id, registry, scheduler, with};
use super::cancel;
use super::scope::Timeout;

/// An `async.timeout` whose body runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit(Id);

/// The outermost `async.timeout` that `task` waits for now, if it called one. It takes no lock that is
/// held for longer than a look.
#[must_use]
pub fn limit_of(task: u64) -> Option<Limit> {
    let child = registry::task(task)?.hot().child;
    if child == 0 {
        return None;
    }
    let scope = registry::scope(child)?;
    let is_limit = scope.timed && scope.details().timeout != Timeout::None;
    is_limit.then_some(Limit(child))
}

/// Ends the time of an `async.timeout` now: its body is cancelled, and it gives `None`. Nothing happens
/// if it has ended.
pub fn end_limit(limit: Limit) {
    with(|world| cancel::end_time(world, limit.0));
}

/// How long the task that runs has until the first `async.timeout` around it is up. `None` without
/// one, and in a simulation, where no time passes outside.
#[must_use]
pub fn time_left() -> Option<Duration> {
    let mut cell = running_cell()?;
    if cell.clock != Clock::Real {
        return None;
    }
    let mut first: Option<i64> = None;
    while let Some(scope) = cell.scope.clone() {
        let due = if scope.timed {
            match scope.details().timeout {
                Timeout::Waiting(due) => Some(due),
                Timeout::Running(Some(key)) => Some(key.due()),
                Timeout::None | Timeout::Running(None) | Timeout::Up => None,
            }
        } else {
            None
        };
        first = first.into_iter().chain(due).min();
        let Some(parent) = registry::task(scope.parent) else {
            break;
        };
        cell = parent;
    }
    let left = first?.saturating_sub(scheduler::real_now(cell.counts().started));
    Some(Duration::from_micros(u64::try_from(left).unwrap_or(0)))
}
