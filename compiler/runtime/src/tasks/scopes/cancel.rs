//! Cancelling tasks and scopes (EFF-35, EFF-36, EFF-46).

use std::mem;
use std::sync::Arc;

use asterion_abi::PANICKED;
use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;

use super::super::cells::{self, Cell};
use super::super::scheduler::{self, Place};
use super::super::scopes::{Cancel, Closure, Code, Outcome, Phase, Reason, State, Timeout, finish};
use super::super::waking::wake;
use super::super::{Id, World, cancelled, locks, outside};

/// The time of `async.timeout` is up: its body is cancelled.
pub(crate) fn time_up(world: &mut World, scope: Id) {
    let Some(found) = world.scopes.get_mut(&scope) else {
        return;
    };
    if found.phase != Phase::Open {
        return;
    }
    found.timeout = Timeout::Up;
    found.suspended = true;
    cancel_scope(world, scope);
}

/// Cancels every task of a scope.
pub(crate) fn cancel_scope(world: &mut World, scope: Id) {
    let Some(found) = world.scopes.get_mut(&scope) else {
        return;
    };
    if found.phase != Phase::Open {
        return;
    }
    found.phase = Phase::Cancelling;
    if let Timeout::Running(key) = &mut found.timeout
        && let Some(key) = key.take()
    {
        let scheduler = found.scheduler;
        scheduler::remove_timer(world, scheduler, key);
    }
    let tasks: Vec<Id> = world
        .scopes
        .get(&scope)
        .map(|found| found.tasks.iter().copied().collect())
        .unwrap_or_default();
    for task in tasks {
        cancel_task(world, task);
    }
}

/// Cancels a task (EFF-36): one that waits stops at once, one that runs at its next operation of
/// `Async`, and one that has not started never does.
pub(crate) fn cancel_task(world: &mut World, task: Id) {
    let Some(found) = world.tasks.get(&task) else {
        return;
    };
    let cell = Arc::clone(&found.cell);
    let child = found.child;
    let state = {
        let mut hot = cell.hot();
        if matches!(hot.state, State::Done) || hot.cancel == Cancel::Unwinding {
            return;
        }
        hot.cancel = Cancel::Asked;
        if hot.defers > 0 {
            return;
        }
        hot.state
    };
    match state {
        State::Waiting(_) if child.is_some() => {
            if let Some(child) = child {
                cancel_scope(world, child);
            }
        }
        // A task that waits for a turn stops at its next operation of `Async`, after its clause
        // gave the turn back.
        State::Waiting(reason) if !matches!(reason, Reason::Turn) => stop_waiting(world, &cell),
        State::Ready => stop_waiting(world, &cell),
        State::Waiting(_) | State::Running | State::Done => {}
    }
}

/// Gives the stop signal to a task that waits or is ready. A task that never started never does,
/// and a value that a channel handed it goes back. Sends and receives do not lock the table, so a
/// task that was ready can wait on a channel by now, and one that waited on a channel can have
/// been handed a value.
fn stop_waiting(world: &mut World, cell: &Arc<Cell>) {
    let mut hot = cell.hot();
    let signal = hot.fiber;
    match hot.state {
        State::Waiting(reason) => {
            drop(hot);
            unhook(world, cell.id, reason);
            let state = cell.hot().state;
            if let State::Ready = state {
                return stop_waiting(world, cell);
            }
            let woken = cell.wake(cancelled(signal));
            cells::schedule_in(world, woken.into_iter().collect());
        }
        State::Ready if signal == 0 => {
            drop(hot);
            let Some(found) = world.tasks.get_mut(&cell.id) else {
                return;
            };
            if let Code::Closure(closure) = mem::replace(&mut found.code, Code::Ended) {
                world.released.extend(closure.parts());
            }
            finish(world, cell.id, Outcome::Cancelled);
        }
        State::Ready => {
            let old = mem::replace(&mut hot.answer, cancelled(signal));
            let results = mem::replace(&mut hot.answer_results, Results::Numbers);
            let handed = hot.handed.take();
            drop(hot);
            let channel = handed.and_then(|channel| world.channels.get(&channel).cloned());
            match channel {
                Some(channel) => channel.give_back(old.value).finish_in(world),
                None => world.release(old.value, results),
            }
        }
        State::Running | State::Done => {}
    }
}

impl Closure {
    /// What the task holds, to let go of when it never runs.
    fn parts(self) -> Vec<u64> {
        let mut parts = vec![self.function, self.handlers];
        parts.extend(self.argument);
        parts
    }
}

/// Every task of a simulation waits, and nothing can wake one, inside of `catch_panic` (MOD-30):
/// each task that waits for something other than its scope goes on with a panic further out, so
/// that its code leaves with what it owns and runs no deferred code. The tasks that wait for their
/// scopes then get the panic from it. Gives back whether there was a task to stop.
pub(crate) fn stop_stuck(world: &mut World, scheduler: Id) -> bool {
    let stuck: Vec<(Id, Reason)> = world
        .tasks
        .iter()
        .filter(|(_, task)| task.scheduler == scheduler && task.child.is_none())
        .filter_map(|(id, task)| match task.cell.hot().state {
            State::Waiting(reason) if !matches!(reason, Reason::Scope) => Some((*id, reason)),
            State::Waiting(_) | State::Ready | State::Running | State::Done => None,
        })
        .collect();
    for (task, reason) in &stuck {
        unhook(world, *task, *reason);
        let panicked = Pair {
            value: 0,
            status: PANICKED,
        };
        wake(world, *task, panicked, Results::Numbers, Place::Back);
    }
    !stuck.is_empty()
}

/// Takes a task that is cancelled out of the line that it waits in.
fn unhook(world: &mut World, task: Id, reason: Reason) {
    match reason {
        Reason::Timer(key) => {
            let scheduler = world.tasks.get(&task).map_or(0, |found| found.scheduler);
            scheduler::remove_timer(world, scheduler, key);
        }
        Reason::Task(target) => {
            if let Some(target) = world.tasks.get_mut(&target) {
                target.waiters.retain(|waiter| *waiter != task);
            }
        }
        Reason::Scope | Reason::Turn => {}
        Reason::Lock(lock) => locks::unhook(world, lock, task),
        Reason::Outside(work) => outside::unhook(world, work),
        Reason::Send(channel) | Reason::Receive(channel) => {
            if let Some(found) = world.channels.get(&channel).cloned() {
                found.unhook(task).finish_in(world);
            }
        }
    }
}

/// The failure of a scope that goes on, of the one it had and a new one, and the one that does not.
pub(crate) fn first_failure(first: Option<Pair>, new: Pair) -> (Pair, Option<Pair>) {
    match first {
        None => (new, None),
        Some(first) if first.status != PANICKED && new.status == PANICKED => (new, Some(first)),
        Some(first) => (first, Some(new)),
    }
}
