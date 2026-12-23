//! How tasks wait and wake (EFF-21, EFF-36), for the code that has the table.

use std::sync::Arc;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::{self, Cell, Pending};
use super::super::scheduler::Place;
use super::super::scopes::cancel_task;
use super::super::scopes::{Cancel, Outcome, Reason, State};
use super::super::{Clock, Id, Running, World, answer, cancelled, registry};

/// The message of the panic when a task waits for one that the program cancelled, or the deferred
/// code of a cancelled task for one that did not give a value.
pub(crate) const WAITED_ON_CANCELLED: &str = "waited on a task that was cancelled";

/// Notes that a task waits, and that its scope had a task that waited.
pub(crate) fn waits(task: Id, reason: Reason) {
    if let Some(found) = registry::task(task) {
        waits_cell(&found, reason);
    }
}

/// The same, when the caller has the task at hand.
pub(crate) fn waits_cell(found: &Cell, reason: Reason) {
    found.waits(reason);
    suspended_cell(found);
}

/// Notes that the scope of a task of a simulation had a task that waited, so that the task that
/// opened it goes on after the others. Tasks of `main` run in no fixed order anyway.
pub(crate) fn suspended(task: Id) {
    if let Some(found) = registry::task(task) {
        suspended_cell(&found);
    }
}

/// The same, when the caller has the task at hand.
fn suspended_cell(found: &Cell) {
    if found.clock == Clock::Real {
        return;
    }
    if let Some(scope) = &found.scope {
        scope.details().suspended = true;
    }
}

/// `async.check()`: the task lets the tasks that are ready run first.
pub(crate) fn take_turns(world: &mut World, task: Id) {
    let Some(cell) = registry::task(task) else {
        return;
    };
    let woken = {
        let mut hot = cell.hot();
        hot.state = State::Ready;
        // The answer that it got before is gone, and `cancel_task` must not let go of it again.
        hot.answer = answer(0);
        hot.answer_results = Results::Numbers;
        cell.queue(&mut hot, Place::Back)
    };
    suspended(task);
    cells::schedule_in(world, woken.into_iter().collect());
}

/// Makes a task that waits ready, with an answer.
pub(crate) fn wake(world: &mut World, task: Id, answer: Pair, results: Results, place: Place) {
    let Some(found) = registry::task(task) else {
        if results == Results::Objects {
            world.released.push(answer.value);
        }
        return;
    };
    wake_cell(world, &found, answer, results, place);
}

/// Makes a task that waits ready, with an answer, when the caller has the task at hand.
pub(crate) fn wake_cell(
    world: &mut World,
    found: &Arc<Cell>,
    answer: Pair,
    results: Results,
    place: Place,
) {
    match found.wake_at(answer, results, place) {
        Ok(woken) => cells::schedule_in(world, woken.into_iter().collect()),
        Err(answer) => world.release(answer.value, results),
    }
}

/// `task.wait()` for a task of `main`, without the table, which tasks on other threads would
/// wait for. The waiter notes that it waits before it looks at the task, unless it was cancelled,
/// and adds itself to the waiters under the lock of the task, where the task notes that it ended.
/// So a task that ends later finds the waiter waiting and wakes it, also while its code still runs
/// until it stops (`Cell::queue`), and a task that ended before gives its value at once. A cancel in
/// between finds the waiter waiting and wakes it with its stop signal, which it then takes.
pub(crate) fn wait_for_alone(running: &Running, target: Id) -> Option<Pair> {
    let Some(found) = registry::task(target) else {
        failure::panic("a task that no longer exists")
    };
    if let Err(stop) = running.cell.waits_unless_cancelled(Reason::Task(target)) {
        return Some(stop);
    }
    let mut hot = found.hot();
    if !matches!(hot.state, State::Done) {
        hot.waiters.push(running.task);
        return None;
    }
    let outcome = hot.outcome;
    drop(hot);
    let mut waiter = running.cell.hot();
    if !matches!(waiter.state, State::Waiting(Reason::Task(on)) if on == target) {
        // A cancel woke it already: it stops with its answer.
        return None;
    }
    waiter.state = State::Running;
    if let Some(Outcome::Value(value)) = outcome {
        drop(waiter);
        if found.results == Results::Objects {
            objects::retain(value);
        }
        return Some(answer(value));
    }
    let no_answer = found.has_no_answer(outcome, waiter.cancel);
    if waiter.cancel == Cancel::Unwinding || waiter.defers > 0 || no_answer {
        drop(waiter);
        return Some(failure::raised(WAITED_ON_CANCELLED));
    }
    waiter.cancel = Cancel::Unwinding;
    Some(cancelled(waiter.fiber))
}

/// Wakes a task of `main` that waits for a task that ended with a value, without the table, as
/// `wake_waiter` does for a value.
pub(crate) fn wake_waiter_alone(waiter: Id, value: u64, results: Results) {
    let Some(found) = registry::task(waiter) else {
        return;
    };
    let (signal, cancel) = {
        let hot = found.hot();
        if !matches!(hot.state, State::Waiting(Reason::Task(_))) {
            return;
        }
        (hot.fiber, hot.cancel)
    };
    let asked = cancel == Cancel::Asked && found.hot().defers == 0;
    let (answered, results) = if asked {
        (cancelled(signal), Results::Numbers)
    } else {
        if results == Results::Objects {
            objects::retain(value);
        }
        (answer(value), results)
    };
    match found.wake_at(answered, results, Place::Back) {
        Ok(woken) => cells::schedule(woken.into_iter().collect()),
        Err(answered) => {
            if results == Results::Objects {
                objects::release(answered.value);
            }
        }
    }
}

/// `task.wait()`: gives back the answer at once, or notes that the task waits. Only under the
/// table, as the end of a task that has waiters is, so that the task ends either before the waiter
/// looks or after it notes that it waits.
pub(crate) fn wait_for(_: &mut World, running: &Running, target: Id) -> Option<Pair> {
    if let Some(stop) = running.cell.stop_if_cancelled() {
        return Some(stop);
    }
    let Some(found) = registry::task(target) else {
        failure::panic("a task that no longer exists")
    };
    let mut hot = found.hot();
    match (hot.state, hot.outcome) {
        (State::Done, Some(Outcome::Value(value))) => {
            drop(hot);
            if found.results == Results::Objects {
                objects::retain(value);
            }
            Some(answer(value))
        }
        (State::Done, outcome) => {
            drop(hot);
            let mut waiter = running.cell.hot();
            let no_answer = found.has_no_answer(outcome, waiter.cancel);
            if waiter.cancel == Cancel::Unwinding || waiter.defers > 0 || no_answer {
                drop(waiter);
                return Some(failure::raised(WAITED_ON_CANCELLED));
            }
            waiter.cancel = Cancel::Unwinding;
            Some(cancelled(waiter.fiber))
        }
        _ => {
            // It notes the waiter under its lock, where it notes that it ended.
            hot.waiters.push(running.task);
            drop(hot);
            waits_cell(&running.cell, Reason::Task(target));
            None
        }
    }
}

/// Wakes a task that waited for `ended`.
pub(crate) fn wake_waiter(world: &mut World, waiter: Id, outcome: Outcome, ended: &Cell) {
    let results = ended.results;
    let Some(found) = registry::task(waiter) else {
        return;
    };
    let mut hot = found.hot();
    if !matches!(hot.state, State::Waiting(Reason::Task(_))) {
        return;
    }
    let cancel = match hot.cancel {
        Cancel::Asked if hot.defers > 0 => Cancel::Unwinding,
        other @ (Cancel::No | Cancel::Asked | Cancel::Unwinding) => other,
    };
    let signal = hot.fiber;
    let has_no_value = matches!(outcome, Outcome::Cancelled | Outcome::Failed(_));
    let waited_on_cancelled =
        ended.has_no_answer(Some(outcome), cancel) || cancel == Cancel::Unwinding && has_no_value;
    if waited_on_cancelled {
        // The waiter panics when it goes on (`suspend`), in its own code.
        hot.pending = Pending::WaitedOnCancelled;
    }
    drop(hot);
    match outcome {
        Outcome::Value(_) if cancel == Cancel::Asked => {
            wake(
                world,
                waiter,
                cancelled(signal),
                Results::Numbers,
                Place::Back,
            );
        }
        Outcome::Value(value) => {
            if results == Results::Objects {
                objects::retain(value);
            }
            wake(world, waiter, answer(value), results, Place::Back);
        }
        Outcome::Cancelled | Outcome::Failed(_) if waited_on_cancelled => {
            wake(world, waiter, answer(0), Results::Numbers, Place::Back);
        }
        Outcome::Cancelled | Outcome::Failed(_) => cancel_task(world, waiter),
    }
}
