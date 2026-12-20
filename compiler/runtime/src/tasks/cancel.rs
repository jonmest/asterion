//! Cancelling tasks and scopes (EFF-35, EFF-36, EFF-46).

use std::mem;

use super::scheduler::{self, Place};
use super::scopes::{Cancel, Closure, Code, Outcome, Phase, Reason, State, Timeout, finish};
use super::waking::wake;
use super::{Id, World, cancelled, channels, locks};
use asterion_abi::PANICKED;

use crate::fibers::Results;
use crate::table::Pair;

/// The time of `async.timeout` is up: its body is cancelled.
pub(super) fn time_up(world: &mut World, scope: Id) {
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
pub(super) fn cancel_scope(world: &mut World, scope: Id) {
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
pub(super) fn cancel_task(world: &mut World, task: Id) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    if matches!(found.state, State::Done) || found.cancel == Cancel::Unwinding {
        return;
    }
    found.cancel = Cancel::Asked;
    if found.defers > 0 {
        return;
    }
    let signal = found.signal();
    match found.state {
        State::Waiting(_) if found.child.is_some() => {
            if let Some(child) = found.child {
                cancel_scope(world, child);
            }
        }
        // A task that waits for a turn stops at its next operation of `Async`, after its clause
        // gave the turn back.
        State::Waiting(reason) if !matches!(reason, Reason::Turn) => {
            unhook(world, task, reason);
            wake(
                world,
                task,
                cancelled(signal),
                Results::Numbers,
                Place::Back,
            );
        }
        State::Ready if signal == 0 => {
            if let Code::Closure(closure) = mem::replace(&mut found.code, Code::Ended) {
                world.released.extend(closure.parts());
            }
            finish(world, task, Outcome::Cancelled);
        }
        State::Ready => {
            let old = mem::replace(&mut found.answer, cancelled(signal));
            let results = mem::replace(&mut found.answer_results, Results::Numbers);
            match found.handed.take() {
                Some(channel) => channels::give_back(world, channel, old.value),
                None => world.release(old.value, results),
            }
        }
        State::Waiting(_) | State::Running | State::Done => {}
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
pub(super) fn stop_stuck(world: &mut World, scheduler: Id) -> bool {
    let stuck: Vec<(Id, Reason)> = world
        .tasks
        .iter()
        .filter(|(_, task)| task.scheduler == scheduler && task.child.is_none())
        .filter_map(|(id, task)| match task.state {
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
        Reason::Send(channel) => channels::unhook_sender(world, channel, task),
        Reason::Receive(channel) => channels::unhook_receiver(world, channel, task),
    }
}

/// The failure of a scope that goes on, of the one it had and a new one, and the one that does not.
pub(super) fn first_failure(first: Option<Pair>, new: Pair) -> (Pair, Option<Pair>) {
    match first {
        None => (new, None),
        Some(first) if first.status != PANICKED && new.status == PANICKED => (new, Some(first)),
        Some(first) => (first, Some(new)),
    }
}
