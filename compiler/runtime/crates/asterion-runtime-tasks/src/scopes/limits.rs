//! The time that is left of the `async.timeout`s around a task, for work outside of the program
//! that tells others how long it may take (PRG-75).

use std::time::Duration;

use super::super::running::running_cell;
use super::super::{Clock, registry, scheduler};
use super::scope::Timeout;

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
        let due = match scope.details().timeout {
            Timeout::Waiting(due) => Some(due),
            Timeout::Running(Some(key)) => Some(key.due()),
            Timeout::None | Timeout::Running(None) | Timeout::Up => None,
        };
        first = first.into_iter().chain(due).min();
        let Some(parent) = registry::task(scope.parent) else {
            break;
        };
        cell = parent;
    }
    let left = first?.saturating_sub(scheduler::real_now(cell.counts.started));
    Some(Duration::from_millis(u64::try_from(left).unwrap_or(0)))
}
