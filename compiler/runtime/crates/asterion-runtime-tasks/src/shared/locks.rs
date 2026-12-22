//! Locks, which let one task at a time run code under them (EFF-47).

use std::collections::VecDeque;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::scheduler::Place;
use super::super::scopes::{self, Cancel, Reason, State};
use super::super::{Id, Running, World, answer, cancelled, channels, registry};

/// A lock.
#[derive(Default)]
pub(crate) struct Lock {
    /// The task that runs code under it; 0 for `main` outside of any task.
    holder: Option<Id>,
    /// The tasks that wait for it, in the order in which they came.
    waiters: VecDeque<Id>,
}

/// Whether a task got a lock.
pub(crate) enum Acquired {
    Now,
    /// It waits for its turn.
    Later,
    /// It was cancelled.
    Stopped(Pair),
    /// It panics with this message, once the table is no longer locked.
    Panics(&'static str),
}

/// Takes the lock for the task, or notes that it waits for it.
pub(crate) fn acquire(
    world: &mut World,
    lock: Id,
    running: Option<&Running>,
    holder: Id,
) -> Acquired {
    let Some(found) = world.locks.get(&lock) else {
        failure::panic("a lock that no longer exists")
    };
    if found.holder == Some(holder) {
        return Acquired::Panics("this task already holds the lock");
    }
    if let Some(running) = running
        && let Some(stop) = running.cell.stop_if_cancelled()
    {
        return Acquired::Stopped(stop);
    }
    let Some(found) = world.locks.get_mut(&lock) else {
        return Acquired::Now;
    };
    if found.holder.is_none() {
        found.holder = Some(holder);
        return Acquired::Now;
    }
    let Some(running) = running else {
        return Acquired::Panics(channels::STUCK);
    };
    found.waiters.push_back(running.task);
    scopes::waits_cell(&running.cell, Reason::Lock(lock));
    Acquired::Later
}

/// Frees the lock if the task holds it, and gives it to the first task that waits for it.
pub(crate) fn release(world: &mut World, lock: Id, holder: Id) {
    let Some(found) = world.locks.get_mut(&lock) else {
        return;
    };
    if found.holder != Some(holder) {
        return;
    }
    found.holder = None;
    while let Some(waiter) = world
        .locks
        .get_mut(&lock)
        .and_then(|found| found.waiters.pop_front())
    {
        let Some(task) = registry::task(waiter) else {
            continue;
        };
        let hot = task.hot();
        if !matches!(hot.state, State::Waiting(Reason::Lock(_))) {
            continue;
        }
        let stops = hot.cancel == Cancel::Asked && hot.defers == 0;
        let signal = hot.fiber;
        drop(hot);
        if stops {
            scopes::wake(
                world,
                waiter,
                cancelled(signal),
                Results::Numbers,
                Place::Back,
            );
            continue;
        }
        if let Some(found) = world.locks.get_mut(&lock) {
            found.holder = Some(waiter);
        }
        scopes::wake(world, waiter, answer(0), Results::Numbers, Place::Back);
        return;
    }
}

/// Frees the locks of a task that panicked, whose code never gives them back.
pub(crate) fn release_all(world: &mut World, holder: Id) {
    let held: Vec<Id> = world
        .locks
        .iter()
        .filter(|(_, lock)| lock.holder == Some(holder))
        .map(|(id, _)| *id)
        .collect();
    for lock in held {
        release(world, lock, holder);
    }
}

/// Takes a task that is cancelled out of the line of a lock.
pub(crate) fn unhook(world: &mut World, lock: Id, task: Id) {
    if let Some(found) = world.locks.get_mut(&lock) {
        found.waiters.retain(|waiter| *waiter != task);
    }
}
