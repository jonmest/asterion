//! Locks, which let one task at a time run code under them, or as many as they have places (EFF-47).

use std::collections::VecDeque;
use std::sync::Arc;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::scheduler::Place;
use super::super::scopes::{self, Cancel, Reason, State};
use super::super::{Id, Running, World, answer, cancelled, channels, registry};

/// A lock.
pub(crate) struct Lock {
    /// How many tasks run code under it at the same time.
    places: usize,
    /// The tasks that do; 0 for `main` outside of any task.
    holders: Vec<Id>,
    /// The tasks that wait for it, in the order in which they came.
    waiters: VecDeque<Id>,
}

impl Lock {
    pub(crate) fn new(places: usize) -> Lock {
        Lock {
            places,
            holders: Vec::new(),
            waiters: VecDeque::new(),
        }
    }
}

/// What a task does if a lock has no place for it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Without {
    Waits,
    GoesOn,
}

/// Whether a task got a lock.
pub(crate) enum Acquired {
    Now,
    /// It waits for its turn.
    Later,
    /// There is no place, and the task does not wait for one.
    Full,
    /// It was cancelled.
    Stopped(Pair),
    /// It panics with this message, once the table is no longer locked.
    Panics(&'static str),
}

/// Takes a place of the lock for the task, or notes that it waits for one.
pub(crate) fn acquire(
    world: &mut World,
    lock: Id,
    running: Option<&Running>,
    holder: Id,
    without: Without,
) -> Acquired {
    let Some(found) = world.locks.get(&lock) else {
        failure::panic("a lock that no longer exists")
    };
    if !found.holders.is_empty() && has_place(found, running, holder) {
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
    if found.holders.len() < found.places {
        found.holders.push(holder);
        return Acquired::Now;
    }
    if without == Without::GoesOn {
        return Acquired::Full;
    }
    let Some(running) = running else {
        return Acquired::Panics(channels::STUCK);
    };
    found.waiters.push_back(running.task);
    scopes::waits_cell(&running.cell, Reason::Lock(lock));
    Acquired::Later
}

/// Whether the task has a place already. The body of `async.scope` and `async.timeout` belongs to the
/// task that called it, and would wait for that one forever.
fn has_place(lock: &Lock, running: Option<&Running>, holder: Id) -> bool {
    let mut holder = holder;
    let mut cell = running.map(|running| Arc::clone(&running.cell));
    while !lock.holders.contains(&holder) {
        let Some(body) = cell else {
            return false;
        };
        holder = match &body.scope {
            Some(scope) if scope.body == body.id => scope.parent,
            Some(_) => return false,
            // The first task of `main` belongs to the code of `main` outside of any task.
            None => 0,
        };
        cell = registry::task(holder);
    }
    true
}

/// Frees the place that the task has, and gives it to the first task that waits for one.
pub(crate) fn release(world: &mut World, lock: Id, holder: Id) {
    let Some(found) = world.locks.get_mut(&lock) else {
        return;
    };
    let Some(place) = found.holders.iter().position(|held| *held == holder) else {
        return;
    };
    found.holders.swap_remove(place);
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
            found.holders.push(waiter);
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
        .filter(|(_, lock)| lock.holders.contains(&holder))
        .map(|(id, _)| *id)
        .collect();
    for lock in held {
        release(world, lock, holder);
    }
}

/// Takes a task that is cancelled out of the line of a lock.
pub(crate) fn unhook(world: &mut World, lock: Id, task: Id) {
    if let Some(found) = world.locks.get_mut(&lock) {
        // Those who are cancelled together stand at the front, one after the other.
        if let Some(place) = found.waiters.iter().position(|waiter| *waiter == task) {
            found.waiters.remove(place);
        }
    }
}
