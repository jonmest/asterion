//! The table of what tasks share beyond themselves and their scopes, under one lock that is never
//! held while code of the program runs, and what is put aside until the lock is let go of.
//!
//! Tasks and scopes have locks of their own and are found by their numbers outside of the table
//! (`registry`), so that starting, running, and ending a task need not lock it. The table is
//! locked for the schedulers, timers, locks, channels, publishers, and turns, and by the code that
//! changes more than one task at once: waiting for another task, a failure, cancelling, the end of
//! a scope. Such code still takes the lock of each task and scope that it changes.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::mem;
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use tokio::sync::watch;

use super::{Clock, stop_results};
use super::{channels, locks, publishers, scheduler, turns};

/// The number of a scheduler, task, scope, lock, channel, or publisher.
pub(super) type Id = u64;

/// What tasks share beyond themselves and their scopes.
pub(super) struct World {
    pub(super) schedulers: BTreeMap<Id, scheduler::Scheduler>,
    pub(super) locks: BTreeMap<Id, Arc<locks::Lock>>,
    pub(super) channels: BTreeMap<Id, Arc<channels::Channel>>,
    pub(super) publishers: BTreeMap<Id, publishers::Publisher>,
    /// The tasks that wait for the turn of a handler, by the number of the turn.
    pub(super) turns: BTreeMap<Id, turns::Line>,
    /// Objects to let go of once the table is no longer locked.
    pub(super) released: Vec<u64>,
    /// What to do once the table is no longer locked.
    pub(super) after: Vec<After>,
    /// The numbers of subscribers that a publish hands a value to, kept to use again.
    pub(super) subscriber_ids: Vec<Id>,
    /// The tasks and channels that the schedulers of `main` numbered, which the next one goes on
    /// from: for the program, they are one scheduler.
    pub(super) numbered: Numbered,
}

/// How many tasks and channels were numbered.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Numbered {
    pub(super) tasks: u64,
    pub(super) channels: u64,
}

/// What happens once the table is no longer locked.
pub(super) enum After {
    /// A timer of `main` is due after this many microseconds.
    Timer {
        scheduler: Id,
        key: scheduler::TimerKey,
        micros: u64,
        /// Ends with the scheduler.
        waiting: watch::Receiver<()>,
    },
    /// The first task of a scheduler of `main` ended, or every task waits.
    Done(SyncSender<scheduler::Finish>, scheduler::Finish),
}

impl World {
    pub(super) const fn new() -> World {
        World {
            schedulers: BTreeMap::new(),
            locks: BTreeMap::new(),
            channels: BTreeMap::new(),
            publishers: BTreeMap::new(),
            turns: BTreeMap::new(),
            released: Vec::new(),
            after: Vec::new(),
            subscriber_ids: Vec::new(),
            numbered: Numbered {
                tasks: 0,
                channels: 0,
            },
        }
    }

    /// Lets go of the value of a failure that no one catches, because the failure of another task
    /// of the scope went on first (EFF-35). The stop signal says whether the value is an object:
    /// the text of a failure for the handlers of the system, or the mark in the place of a token,
    /// or the fiber of a `handle`.
    pub(super) fn drop_failure(&mut self, failed: Pair) {
        self.release(failed.value, stop_results(failed));
    }

    /// Lets go of a value later, if it is an object.
    pub(super) fn release(&mut self, value: u64, results: Results) {
        if results == Results::Objects {
            self.released.push(value);
        }
    }
}

/// Marks a value that a task hands to others as shared, when the tasks of its scheduler run at the
/// same time: a value of a simulation stays on its thread.
pub(super) fn hand_over(clock: Clock, value: u64, results: Results) {
    if results == Results::Objects && clock == Clock::Real {
        objects::share(value);
    }
}

static WORLD: Mutex<World> = Mutex::new(World::new());

thread_local! {
    /// The buffers that a `with` used, to use again in the next one on this thread. A release can
    /// call into the table again, so this is a stack.
    static SCRATCH: RefCell<Vec<(Vec<u64>, Vec<After>)>> = const { RefCell::new(Vec::new()) };
}

/// Does something with the table, and then does what it put aside: lets go of objects, and starts
/// tasks and timers of `main`.
pub(super) fn with<R>(change: impl FnOnce(&mut World) -> R) -> R {
    let (mut released, mut after) = SCRATCH
        .with(|scratch| scratch.borrow_mut().pop())
        .unwrap_or_default();
    let result = {
        let mut world = WORLD.lock().unwrap_or_else(PoisonError::into_inner);
        let before_released = mem::replace(&mut world.released, released);
        let before_after = mem::replace(&mut world.after, after);
        let result = change(&mut world);
        released = mem::replace(&mut world.released, before_released);
        after = mem::replace(&mut world.after, before_after);
        result
    };
    for object in released.drain(..) {
        objects::release(object);
    }
    for action in after.drain(..) {
        scheduler::after(action);
    }
    SCRATCH.with(|scratch| scratch.borrow_mut().push((released, after)));
    result
}

#[cfg(test)]
mod tests {
    use super::{SCRATCH, with};

    // [EFF-32]
    #[test]
    fn a_with_keeps_the_capacity_of_the_buffers_of_the_one_before() {
        let mut reserved = 0;
        with(|world| {
            world.released.reserve(8);
            reserved = world.released.capacity();
        });
        let mut again = 0;
        with(|world| again = world.released.capacity());
        assert!(reserved >= 8);
        assert_eq!(again, reserved);
        SCRATCH.with(|scratch| assert!(!scratch.borrow().is_empty()));
    }
}
