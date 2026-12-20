//! How tasks wait and wake (EFF-21, EFF-36).

use super::scheduler::{self, Place};
use super::scopes::cancel_task;
use super::scopes::{Cancel, Outcome, Reason, State};
use super::{Id, Running, World, answer, cancelled};
use crate::fibers::Results;
use crate::table::Pair;
use crate::{caught, failure, objects};

/// The message of the panic when the deferred code of a cancelled task waits for a task that did
/// not give a value.
pub(super) const WAITED_ON_CANCELLED: &str = "waited on a task that was cancelled";

/// Stops a task that was cancelled at its next operation of `Async`: gives back its signal.
pub(super) fn stop_if_cancelled(world: &mut World, task: Id) -> Option<Pair> {
    let found = world.tasks.get_mut(&task)?;
    if found.cancel != Cancel::Asked || found.defers > 0 {
        return None;
    }
    found.cancel = Cancel::Unwinding;
    Some(cancelled(found.signal()))
}

/// Notes that a task waits, and that its scope had a task that waited.
pub(super) fn waits(world: &mut World, task: Id, reason: Reason) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    found.state = State::Waiting(reason);
    if let Some(scope) = found.scope.and_then(|scope| world.scopes.get_mut(&scope)) {
        scope.suspended = true;
    }
}

/// After a task got its answer: notes whether it is its stop signal.
pub(super) fn answered(world: &mut World, task: Id, answer: Pair) {
    if let Some(found) = world.tasks.get_mut(&task)
        && answer.status != 0
        && answer.status == found.signal()
    {
        found.cancel = Cancel::Unwinding;
    }
}

/// Deferred code with effects starts or ends in a task.
pub(super) fn defers(world: &mut World, task: Id, change: i32) {
    if let Some(found) = world.tasks.get_mut(&task) {
        found.defers = found.defers.saturating_add_signed(change);
    }
}

/// `async.check()`: the task lets the tasks that are ready run first.
pub(super) fn take_turns(world: &mut World, task: Id) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    found.state = State::Ready;
    let scheduler = found.scheduler;
    if let Some(scope) = found.scope.and_then(|scope| world.scopes.get_mut(&scope)) {
        scope.suspended = true;
    }
    scheduler::ready(world, scheduler, task, Place::Back);
}

/// Makes a task that waits ready, with an answer.
pub(super) fn wake(world: &mut World, task: Id, answer: Pair, results: Results, place: Place) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    if !matches!(found.state, State::Waiting(_)) {
        world.release(answer.value, results);
        return;
    }
    found.state = State::Ready;
    found.answer = answer;
    found.answer_results = results;
    let scheduler = found.scheduler;
    scheduler::ready(world, scheduler, task, place);
}

/// `async.wait(task)`: gives back the answer at once, or notes that the task waits.
pub(super) fn wait_for(world: &mut World, running: Running, target: Id) -> Option<Pair> {
    if let Some(stop) = stop_if_cancelled(world, running.task) {
        return Some(stop);
    }
    let Some(found) = world.tasks.get_mut(&target) else {
        failure::panic("a task that no longer exists")
    };
    match (found.state, found.outcome) {
        (State::Done, Some(Outcome::Value(value))) => {
            if found.results == Results::Objects {
                objects::retain(value);
            }
            Some(answer(value))
        }
        (State::Done, _) => {
            let waiter = world.tasks.get_mut(&running.task)?;
            if waiter.cancel == Cancel::Unwinding || waiter.defers > 0 {
                return Some(failure::raised(WAITED_ON_CANCELLED));
            }
            waiter.cancel = Cancel::Unwinding;
            Some(cancelled(waiter.signal()))
        }
        _ => {
            found.waiters.push(running.task);
            waits(world, running.task, Reason::Task(target));
            None
        }
    }
}

/// Wakes a task that waited for one that ended.
pub(super) fn wake_waiter(world: &mut World, waiter: Id, outcome: Outcome, results: Results) {
    let Some(found) = world.tasks.get(&waiter) else {
        return;
    };
    if !matches!(found.state, State::Waiting(Reason::Task(_))) {
        return;
    }
    let cancel = match found.cancel {
        Cancel::Asked if found.defers > 0 => Cancel::Unwinding,
        other @ (Cancel::No | Cancel::Asked | Cancel::Unwinding) => other,
    };
    let signal = found.signal();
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
        Outcome::Cancelled | Outcome::Failed(_) if cancel == Cancel::Unwinding => {
            if !caught::exists() {
                failure::panic(WAITED_ON_CANCELLED)
            }
            // The waiter panics when it goes on (`suspend`), where a catch around it is active.
            if let Some(found) = world.tasks.get_mut(&waiter) {
                found.pending = Some(WAITED_ON_CANCELLED);
            }
            wake(world, waiter, answer(0), Results::Numbers, Place::Back);
        }
        Outcome::Cancelled | Outcome::Failed(_) => cancel_task(world, waiter),
    }
}
