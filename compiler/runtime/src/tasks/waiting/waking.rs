//! How tasks wait and wake (EFF-21, EFF-36), for the code that has the table.

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::{caught, failure};

use super::super::cells;
use super::super::scheduler::Place;
use super::super::scopes::cancel_task;
use super::super::scopes::{Cancel, Outcome, Reason, State};
use super::super::{Clock, Id, Running, World, answer, cancelled};

/// The message of the panic when the deferred code of a cancelled task waits for a task that did
/// not give a value.
pub(crate) const WAITED_ON_CANCELLED: &str = "waited on a task that was cancelled";

/// Notes that a task waits, and that its scope had a task that waited.
pub(crate) fn waits(world: &mut World, task: Id, reason: Reason) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    found.cell.waits(reason);
    suspended(world, task);
}

/// Notes that the scope of a task of a simulation had a task that waited, so that the task that
/// opened it goes on after the others. Tasks of `main` run in no fixed order anyway.
pub(crate) fn suspended(world: &mut World, task: Id) {
    let Some(found) = world.tasks.get(&task) else {
        return;
    };
    if found.cell.clock == Clock::Real {
        return;
    }
    if let Some(scope) = found.scope.and_then(|scope| world.scopes.get_mut(&scope)) {
        scope.suspended = true;
    }
}

/// `async.check()`: the task lets the tasks that are ready run first.
pub(crate) fn take_turns(world: &mut World, task: Id) {
    let Some(found) = world.tasks.get(&task) else {
        return;
    };
    let cell = found.cell.clone();
    let woken = {
        let mut hot = cell.hot();
        hot.state = State::Ready;
        cell.queue(&mut hot, Place::Back)
    };
    suspended(world, task);
    cells::schedule_in(world, woken.into_iter().collect());
}

/// Makes a task that waits ready, with an answer.
pub(crate) fn wake(world: &mut World, task: Id, answer: Pair, results: Results, place: Place) {
    let Some(found) = world.tasks.get(&task) else {
        if results == Results::Objects {
            world.released.push(answer.value);
        }
        return;
    };
    match found.cell.wake_at(answer, results, place) {
        Ok(woken) => cells::schedule_in(world, woken.into_iter().collect()),
        Err(answer) => world.release(answer.value, results),
    }
}

/// `async.wait(task)`: gives back the answer at once, or notes that the task waits.
pub(crate) fn wait_for(world: &mut World, running: &Running, target: Id) -> Option<Pair> {
    if let Some(stop) = running.cell.stop_if_cancelled() {
        return Some(stop);
    }
    let Some(found) = world.tasks.get_mut(&target) else {
        failure::panic("a task that no longer exists")
    };
    let state = found.cell.hot().state;
    match (state, found.outcome) {
        (State::Done, Some(Outcome::Value(value))) => {
            if found.results == Results::Objects {
                objects::retain(value);
            }
            Some(answer(value))
        }
        (State::Done, _) => {
            let mut waiter = running.cell.hot();
            if waiter.cancel == Cancel::Unwinding || waiter.defers > 0 {
                drop(waiter);
                return Some(failure::raised(WAITED_ON_CANCELLED));
            }
            waiter.cancel = Cancel::Unwinding;
            Some(cancelled(waiter.fiber))
        }
        _ => {
            found.waiters.push(running.task);
            waits(world, running.task, Reason::Task(target));
            None
        }
    }
}

/// Wakes a task that waited for one that ended.
pub(crate) fn wake_waiter(world: &mut World, waiter: Id, outcome: Outcome, results: Results) {
    let Some(found) = world.tasks.get(&waiter) else {
        return;
    };
    let mut hot = found.cell.hot();
    if !matches!(hot.state, State::Waiting(Reason::Task(_))) {
        return;
    }
    let cancel = match hot.cancel {
        Cancel::Asked if hot.defers > 0 => Cancel::Unwinding,
        other @ (Cancel::No | Cancel::Asked | Cancel::Unwinding) => other,
    };
    let signal = hot.fiber;
    let waited_on_cancelled =
        cancel == Cancel::Unwinding && matches!(outcome, Outcome::Cancelled | Outcome::Failed(_));
    if waited_on_cancelled {
        if !caught::exists() {
            failure::panic(WAITED_ON_CANCELLED)
        }
        // The waiter panics when it goes on (`suspend`), where a catch around it is active.
        hot.pending = Some(WAITED_ON_CANCELLED);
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
