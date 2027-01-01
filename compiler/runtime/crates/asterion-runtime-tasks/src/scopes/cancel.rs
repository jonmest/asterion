//! Cancelling tasks and scopes (EFF-35, EFF-36, EFF-46).

use std::mem;
use std::sync::Arc;

use asterion_abi::PANICKED;
use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;

use super::super::cells::{self, Cell, Stops};
use super::super::scheduler::{self, Place};
use super::super::scopes::{Cancel, Code, Outcome, Reason, Scope, State, Timeout, finish};
use super::super::waking::wake;
use super::super::{Id, World, cancelled, locks, registry};

/// The time of `async.timeout` is up: its body is cancelled.
pub(crate) fn time_up(world: &mut World, scope: Id) {
    let Some(found) = registry::scope(scope) else {
        return;
    };
    if found.is_cancelling() {
        return;
    }
    {
        let mut details = found.details();
        details.timeout = Timeout::Up;
        details.suspended = true;
        found.time_limit_armed();
    }
    cancel_scope(world, &found);
}

/// Ends the time of `async.timeout` before it is up.
pub(super) fn end_time(world: &mut World, scope: Id) {
    let Some(found) = registry::scope(scope) else {
        return;
    };
    stop_timer(world, &found);
    time_up(world, scope);
}

/// Takes the timer of an `async.timeout` away, if it was set.
fn stop_timer(world: &mut World, scope: &Scope) {
    let timer = match &mut scope.details().timeout {
        Timeout::Running(key) => key.take(),
        Timeout::None | Timeout::Waiting(_) | Timeout::Up => None,
    };
    if let Some(key) = timer {
        scheduler::remove_timer(world, scope.origin.scheduler, key);
    }
}

/// Cancels every task of a scope.
pub(crate) fn cancel_scope(world: &mut World, scope: &Scope) {
    let tasks = begin_cancel(world, scope);
    cancel_all(world, tasks);
}

/// Notes that a scope is cancelled, and gives back the tasks to cancel in it, the last one first.
fn begin_cancel(world: &mut World, scope: &Scope) -> Vec<Id> {
    if !scope.begin_cancel() {
        return Vec::new();
    }
    stop_timer(world, scope);
    let mut tasks = scope.tasks();
    tasks.reverse();
    tasks
}

/// Cancels tasks, the last one first, each with the tasks of the scope that it waits for. This is a
/// loop, because scopes can be nested more deeply than a thread has room for calls.
fn cancel_all(world: &mut World, tasks: Vec<Id>) {
    let mut left = tasks;
    while let Some(task) = left.pop() {
        if let Some(child) = cancel_one(world, task) {
            left.extend(begin_cancel(world, &child));
        }
    }
}

/// Cancels a task (EFF-36): one that waits stops at once, one that runs at its next operation of
/// `Async`, and one that has not started never does.
pub(crate) fn cancel_task(world: &mut World, task: Id) {
    let Some(child) = cancel_one(world, task) else {
        return;
    };
    let mut left = begin_cancel(world, &child);
    while let Some(task) = left.pop() {
        if let Some(child) = cancel_one(world, task) {
            left.extend(begin_cancel(world, &child));
        }
    }
}

/// Cancels a task alone, and gives back the scope that it waits for, which is cancelled next.
fn cancel_one(world: &mut World, task: Id) -> Option<Arc<Scope>> {
    let cell = registry::task(task)?;
    let (state, child) = {
        let mut hot = cell.hot();
        if matches!(hot.state, State::Done) || hot.cancel == Cancel::Unwinding {
            return None;
        }
        cell.ask_to_cancel(&mut hot);
        if hot.defers > 0 {
            hot.stops = Stops::AfterDefers;
            return None;
        }
        (hot.state, hot.child)
    };
    match state {
        State::Waiting(_) if child != 0 => return registry::scope(child),
        // A task that waits for a turn stops at its next operation of `Async`, after its clause
        // gave the turn back.
        State::Waiting(reason) if !matches!(reason, Reason::Turn) => stop_waiting(world, &cell),
        State::Ready => stop_waiting(world, &cell),
        State::Waiting(_) | State::Running | State::Done => {}
    }
    None
}

/// Gives the stop signal to a task that waits or is ready. Some wake a task without the table, so it can
/// have gone on since its cancel was noted: then it stops at its next operation of `Async`, but not in
/// deferred code, which it can have begun by now.
fn stop_waiting(world: &mut World, cell: &Arc<Cell>) {
    let state = {
        let hot = cell.hot();
        if hot.defers > 0 {
            return;
        }
        hot.state
    };
    if let State::Waiting(reason) = state {
        if !unhook(world, cell, reason) {
            return;
        }
        let mut stops = false;
        let woken = cell.wake_if(|hot| {
            stops = matches!(hot.state, State::Waiting(_)) && hot.defers == 0;
            stops.then(|| (cancelled(hot.fiber), Results::Numbers))
        });
        cells::schedule_in(world, woken);
        if stops {
            return;
        }
    }
    stop_ready(world, cell);
}

/// Gives the stop signal to a task that is ready. A task that never started never does, a value that a channel handed
/// it goes back, and one that has the result of work outside of the program goes on with it to its next operation of
/// `Async`.
fn stop_ready(world: &mut World, cell: &Arc<Cell>) {
    let mut hot = cell.hot();
    if hot.defers > 0 {
        return;
    }
    let signal = hot.fiber;
    match hot.state {
        State::Ready if signal == 0 => {
            // It is done at once, so that it does not start on another thread meanwhile.
            hot.state = State::Done;
            let code = mem::replace(&mut hot.code, Code::Ended);
            drop(hot);
            if let Code::Closure(closure) = code {
                world.released.push(closure.function);
                if closure.argument != 0 {
                    world.released.push(closure.argument);
                }
            }
            finish(world, cell, Outcome::Cancelled);
        }
        // A panic of its scope goes on, whatever happens to the task (EFF-35).
        State::Ready if hot.answer.status == PANICKED => {}
        State::Ready if hot.outside.is_some() => {}
        State::Ready => {
            let old = mem::replace(&mut hot.answer, cancelled(signal));
            let results = mem::replace(&mut hot.answer_results, Results::Numbers);
            let handed = mem::replace(&mut hot.handed, 0);
            drop(hot);
            let channel = (handed != 0)
                .then(|| world.channels.get(&handed).cloned())
                .flatten();
            match channel {
                Some(channel) => channel.give_back(old.value).finish_in(world),
                // The failure of its scope, which another one of the scope around came before.
                None if old.status != 0 && old.status != signal => world.drop_failure(old),
                None => world.release(old.value, results),
            }
        }
        State::Waiting(_) | State::Running | State::Done => {}
    }
}

/// Every task of a simulation waits, and nothing can wake one, inside of `catch_panic` (MOD-30):
/// each task that waits for something other than its scope goes on with a panic further out, so
/// that its code leaves with what it owns and runs no deferred code. The tasks that wait for their
/// scopes then get the panic from it. Gives back whether there was a task to stop.
pub(crate) fn stop_stuck(world: &mut World, scheduler: Id) -> bool {
    let stuck: Vec<(Arc<Cell>, Reason)> = registry::tasks_of(scheduler)
        .into_iter()
        .filter_map(|(_, task)| {
            let hot = task.hot();
            match hot.state {
                State::Waiting(reason) if hot.child == 0 && !matches!(reason, Reason::Scope) => {
                    drop(hot);
                    Some((task, reason))
                }
                State::Waiting(_) | State::Ready | State::Running | State::Done => None,
            }
        })
        .collect();
    for (task, reason) in &stuck {
        unhook(world, task, *reason);
        let panicked = Pair {
            value: 0,
            status: PANICKED,
        };
        wake(world, task.id, panicked, Results::Numbers, Place::Back);
    }
    !stuck.is_empty()
}

/// Takes a task that is cancelled out of the line that it waits in, unless it waits in deferred code by
/// now. Gives back `false` if it goes on with what it waited for.
fn unhook(world: &mut World, task: &Cell, reason: Reason) -> bool {
    match reason {
        Reason::Timer(key) => scheduler::remove_timer(world, task.scheduler, key),
        Reason::Task(target) => {
            if let Some(target) = registry::task(target) {
                target.hot().waiters.retain(|waiter| waiter.id != task.id);
            }
        }
        Reason::Scope | Reason::Turn => {}
        Reason::Lock(lock) => locks::unhook(world, lock, task.id),
        Reason::Outside(_) => {
            let work = {
                let hot = task.hot();
                hot.outside.clone().filter(|_| hot.defers == 0)
            };
            return work.is_none_or(|work| work.cancel());
        }
        Reason::Send(channel) | Reason::Receive(channel) => {
            if let Some(found) = world.channels.get(&channel).cloned() {
                found.unhook(task).finish_in(world);
            }
        }
    }
    true
}

/// The failure of a scope that goes on, of the one it had and a new one, and the one that does not.
pub(crate) fn first_failure(first: Option<Pair>, new: Pair) -> (Pair, Option<Pair>) {
    match first {
        None => (new, None),
        Some(first) if first.status != PANICKED && new.status == PANICKED => (new, Some(first)),
        Some(first) => (first, Some(new)),
    }
}
