//! How tasks wait and wake (EFF-21, EFF-36), for the code that has the table.

use std::sync::Arc;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::{self, Cell, Hot, Pending, Woken};
use super::super::scheduler::Place;
use super::super::scopes::{Cancel, Outcome, Reason, State};
use super::super::{Clock, Id, Running, World, answer, cancelled, registry};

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
pub(crate) fn suspended_cell(found: &Cell) {
    if found.clock == Clock::Real {
        return;
    }
    if let Some(scope) = &found.scope {
        scope.details().suspended = true;
    }
}

/// `async.check()`: the task lets the tasks that are ready run first.
pub(crate) fn take_turns(world: &mut World, cell: &Arc<Cell>) {
    let woken = take_turns_cell(cell);
    suspended_cell(cell);
    cells::schedule_in(world, woken);
}

/// The same for the cell of the task, outside of the table.
pub(crate) fn take_turns_cell(cell: &Arc<Cell>) -> Option<Woken> {
    let mut hot = cell.hot();
    hot.state = State::Ready;
    // The answer that it got before is gone, and `cancel_task` must not let go of it again.
    hot.answer = answer(0);
    hot.answer_results = Results::Numbers;
    cell.queue(&mut hot, Place::Back)
}

/// Makes a task that waits ready, with an answer.
pub(crate) fn wake(world: &mut World, task: Id, answer: Pair, results: Results, place: Place) {
    let Some(found) = registry::task(task) else {
        if results == Results::Objects {
            world.released.push(answer.value);
        }
        return;
    };
    wake_cell(world, found, answer, results, place);
}

/// Makes a task that waits ready, with an answer, when the caller has the task at hand.
pub(crate) fn wake_cell(
    world: &mut World,
    found: Arc<Cell>,
    answer: Pair,
    results: Results,
    place: Place,
) {
    match found.wake_at_owned(answer, results, place) {
        Ok(woken) => cells::schedule_in(world, woken),
        Err(answer) => world.release(answer.value, results),
    }
}

/// `task.wait()` for a task of `main`, without the table, which tasks on other threads would
/// wait for. The waiter notes that it waits before it looks at the task, unless it was cancelled,
/// and adds itself to the waiters under the lock of the task, where the task notes that it ended.
/// So a task that ends later finds the waiter waiting and wakes it, also while its code still runs
/// until it stops (`Cell::queue`), and a task that ended before gives its value at once. A cancel in
/// between finds the waiter waiting and wakes it with its stop signal, which it then takes.
pub(crate) fn wait_for_alone(running: &Running, found: &Cell) -> Option<Pair> {
    if let Err(stop) = running.cell.waits_unless_cancelled(Reason::Task(found.id)) {
        return Some(stop);
    }
    let mut hot = found.hot();
    if !matches!(hot.state, State::Done) {
        hot.waiters.push(Arc::clone(&running.cell));
        return None;
    }
    let outcome = hot.outcome;
    drop(hot);
    {
        let mut waiter = running.cell.hot();
        if !waits_for(&waiter, found) {
            // A cancel woke it already: it stops with its answer.
            return None;
        }
        waiter.state = State::Running;
    }
    Some(result_of(found, outcome, &running.cell))
}

/// The value of a task of `main` that ended with one, for a task that would wait for it. `None` if there is more to do:
/// the task has not ended or has no value, or the one that asks was cancelled.
pub(crate) fn value_of_ended(target: &Cell, waiter: &Cell) -> Option<Pair> {
    if target.clock != Clock::Real || waiter.is_asked() {
        return None;
    }
    let value = match target.hot().outcome {
        Some(Outcome::Value(value)) => value,
        Some(Outcome::Cancelled | Outcome::Failed(_)) | None => return None,
    };
    // The object of the task has the value for as long as the caller has the object.
    if target.results == Results::Objects {
        objects::retain(value);
    }
    Some(answer(value))
}

/// What `waiter` gets at once, which waits for a task that ended.
fn result_of(ended: &Cell, outcome: Option<Outcome>, waiter: &Arc<Cell>) -> Pair {
    if let Some(Outcome::Value(value)) = outcome {
        if ended.results == Results::Objects {
            objects::retain(value);
        }
        return answer(value);
    }
    if is_stopped_from_outside(waiter) {
        let mut hot = waiter.hot();
        hot.cancel = Cancel::Unwinding;
        return cancelled(hot.fiber);
    }
    let message = without_result(outcome).message();
    failure::raised(message.unwrap_or_default())
}

/// Whether a scope around the task was cancelled, which reaches the task in a moment. Nothing cancels
/// what runs in deferred code.
fn is_stopped_from_outside(task: &Arc<Cell>) -> bool {
    let mut around = Some(Arc::clone(task));
    while let Some(task) = around {
        let Some(scope) = &task.scope else {
            return false;
        };
        if task.hot().defers > 0 {
            return false;
        }
        if scope.is_cancelling() {
            return true;
        }
        around = registry::task(scope.parent);
    }
    false
}

/// The panic of a task that waits for one without a result. Nobody stops the one that waits, so it
/// would go on without a value, or end and nobody would learn why.
fn without_result(outcome: Option<Outcome>) -> Pending {
    match outcome {
        Some(Outcome::Failed(_)) => Pending::WaitedOnFailed,
        Some(Outcome::Value(_) | Outcome::Cancelled) | None => Pending::WaitedOnCancelled,
    }
}

/// Gives a task that waited for `ended` its result, and gives it back if it has to be scheduled. This
/// needs no table: a task of `main` that ends with its value does it without.
pub(crate) fn wake_waiter(found: Arc<Cell>, ended: &Cell, outcome: Outcome) -> Option<Woken> {
    let has_result = matches!(outcome, Outcome::Value(_));
    let is_stopped = !has_result && is_stopped_from_outside(&found);
    found
        .wake_if_owned(|hot| {
            if !waits_for(hot, ended) {
                return None;
            }
            if is_stopped || hot.cancel == Cancel::Asked && hot.defers == 0 {
                return Some((cancelled(hot.fiber), Results::Numbers));
            }
            let Outcome::Value(value) = outcome else {
                // It panics when it goes on (`suspend`), in its own code.
                hot.pending = without_result(Some(outcome));
                return Some((answer(0), Results::Numbers));
            };
            if ended.results == Results::Objects {
                objects::retain(value);
            }
            Some((answer(value), ended.results))
        })
        .1
}

/// Whether a task waits for `ended`. One that was cancelled on its way into that wait is among the
/// waiters of `ended` still, and can wait for another task in its deferred code.
fn waits_for(waiter: &Hot, ended: &Cell) -> bool {
    matches!(waiter.state, State::Waiting(Reason::Task(on)) if on == ended.id)
}

/// `task.wait()`: gives back the answer at once, or notes that the task waits. Only under the
/// table, as the end of a task that has waiters is, so that the task ends either before the waiter
/// looks or after it notes that it waits.
pub(crate) fn wait_for(_: &mut World, running: &Running, found: &Cell) -> Option<Pair> {
    if let Some(stop) = running.cell.stop_if_cancelled() {
        return Some(stop);
    }
    let mut hot = found.hot();
    if matches!(hot.state, State::Done) {
        let outcome = hot.outcome;
        drop(hot);
        return Some(result_of(found, outcome, &running.cell));
    }
    // It notes the waiter under its lock, where it notes that it ended.
    hot.waiters.push(Arc::clone(&running.cell));
    drop(hot);
    waits_cell(&running.cell, Reason::Task(found.id));
    None
}
