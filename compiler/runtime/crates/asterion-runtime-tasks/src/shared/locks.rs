//! Locks, which let one task at a time run code under them, or as many as they have places (EFF-47).
//!
//! Each lock has a lock of its own, and its object points to it, so taking and freeing a place does not lock the table.
//! The table has them only to find those of a task that panicked. A place that is freed goes directly to the task that
//! has waited longest, because tasks get their turn in the order in which they came.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;

use super::super::cells::{self, Woken};
use super::super::scopes::{self, Cancel, Reason, State};
use super::super::{Id, Running, World, answer, cancelled, channels, registry};

/// A lock.
pub(crate) struct Lock {
    pub(crate) id: Id,
    /// How many tasks run code under it at the same time.
    places: usize,
    inner: Mutex<Inner>,
}

/// What changes in a lock.
#[derive(Default)]
struct Inner {
    /// The tasks that run code under it; 0 for `main` outside of any task.
    holders: Vec<Id>,
    /// The tasks that wait for it, in the order in which they came.
    waiters: VecDeque<Id>,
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
    /// It panics with this message, once the lock is let go of.
    Panics(&'static str),
}

impl Lock {
    pub(crate) fn new(places: usize) -> Arc<Lock> {
        Arc::new(Lock {
            id: registry::next(),
            places,
            inner: Mutex::default(),
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a place for the task, or notes that it waits for one.
    pub(crate) fn acquire(
        &self,
        running: Option<&Running>,
        holder: Id,
        without: Without,
    ) -> Acquired {
        let mut inner = self.inner();
        if !inner.holders.is_empty() && has_place(&inner.holders, running, holder) {
            return Acquired::Panics(
                "this task already has this lock, so it would wait for itself forever",
            );
        }
        if let Some(running) = running
            && let Some(stop) = running.cell.stop_if_cancelled()
        {
            return Acquired::Stopped(stop);
        }
        if inner.holders.len() < self.places {
            inner.holders.push(holder);
            return Acquired::Now;
        }
        if without == Without::GoesOn {
            return Acquired::Full;
        }
        let Some(running) = running else {
            return Acquired::Panics(channels::STUCK);
        };
        // A cancel that comes from here on finds the task waiting, and takes it out of the line once this is let go of.
        if let Err(stop) = running.cell.waits_unless_cancelled(Reason::Lock(self.id)) {
            return Acquired::Stopped(stop);
        }
        scopes::suspended_cell(&running.cell);
        inner.waiters.push_back(running.task);
        Acquired::Later
    }

    /// Frees the place that the task has, and gives it to the first task that waits for one, which has to be scheduled
    /// then.
    #[must_use]
    pub(crate) fn release(&self, holder: Id) -> Vec<Woken> {
        let mut woken = Vec::new();
        let mut inner = self.inner();
        let Some(place) = inner.holders.iter().position(|held| *held == holder) else {
            return woken;
        };
        inner.holders.swap_remove(place);
        while let Some(waiter) = inner.waiters.pop_front() {
            let Some(task) = registry::task(waiter) else {
                continue;
            };
            let mut gets = false;
            let (_, woke) = task.wake_if_owned(|hot| {
                if !matches!(hot.state, State::Waiting(Reason::Lock(lock)) if lock == self.id) {
                    return None;
                }
                if hot.cancel == Cancel::Asked && hot.defers == 0 {
                    return Some((cancelled(hot.fiber), Results::Numbers));
                }
                gets = true;
                Some((answer(0), Results::Numbers))
            });
            if let Some(found) = woke {
                woken.push(found);
            }
            if gets {
                inner.holders.push(waiter);
                break;
            }
        }
        woken
    }

    /// Takes a task that is cancelled out of the line.
    pub(crate) fn unhook(&self, task: Id) {
        let mut inner = self.inner();
        // Those who are cancelled together stand at the front, one after the other.
        if let Some(place) = inner.waiters.iter().position(|waiter| *waiter == task) {
            inner.waiters.remove(place);
        }
    }
}

/// Whether the task has a place already. The body of `async.scope` and `async.timeout` belongs to the
/// task that called it, and would wait for that one forever.
fn has_place(holders: &[Id], running: Option<&Running>, holder: Id) -> bool {
    if holders.contains(&holder) {
        return true;
    }
    let Some(running) = running else {
        return false;
    };
    let Some(scope) = &running.cell.scope else {
        // The first task of `main` belongs to the code of `main` outside of any task.
        return holders.contains(&0);
    };
    if scope.body != running.cell.id {
        return false;
    }
    let mut holder = scope.parent;
    let mut cell = registry::task(holder);
    loop {
        if holders.contains(&holder) {
            return true;
        }
        let Some(body) = cell else {
            return false;
        };
        holder = match &body.scope {
            Some(scope) if scope.body == body.id => scope.parent,
            Some(_) => return false,
            None => 0,
        };
        cell = registry::task(holder);
    }
}

/// Frees the places of a task that panicked, whose code never gives them back.
pub(crate) fn release_all(world: &mut World, holder: Id) {
    let held: Vec<Arc<Lock>> = world
        .locks
        .values()
        .filter(|lock| lock.inner().holders.contains(&holder))
        .map(Arc::clone)
        .collect();
    for lock in held {
        let woken = lock.release(holder);
        cells::schedule_in(world, woken);
    }
}

/// Takes a task that is cancelled out of the line of a lock.
pub(crate) fn unhook(world: &World, lock: Id, task: Id) {
    if let Some(lock) = world.locks.get(&lock) {
        lock.unhook(task);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;

    use super::super::super::cells::{Cell, Counts, NewTask, Origin};
    use super::super::super::scopes::{Cancel, Code, State};
    use super::super::super::{Clock, Running, registry};
    use super::{Acquired, Lock, Without};

    /// A task that nobody runs: what happens to it is only noted.
    fn task() -> Running {
        let origin = Origin {
            scheduler: 0,
            clock: Clock::Simulated,
            counts: Arc::new(Counts::new(Frame::here())),
        };
        let new = NewTask {
            scope: None,
            number: 0,
            code: Code::Started,
            results: Results::Numbers,
            caught: Caught::No,
            held: false,
        };
        let cell = Cell::new(registry::next(), &origin, new);
        cell.hot().state = State::Running;
        registry::add_task(&cell);
        Running {
            scheduler: 0,
            task: cell.id,
            clock: Clock::Simulated,
            cell,
        }
    }

    fn asks(lock: &Lock, task: &Running) -> &'static str {
        match lock.acquire(Some(task), task.task, Without::Waits) {
            Acquired::Now => "has it",
            Acquired::Later => "waits",
            Acquired::Full => "goes on without",
            Acquired::Stopped(_) => "stops",
            Acquired::Panics(message) => message,
        }
    }

    fn is_woken(task: &Running) -> bool {
        matches!(task.cell.hot().state, State::Ready)
    }

    // [EFF-47]
    #[test]
    fn a_place_goes_to_the_task_that_came_first_and_nobody_takes_it_before() {
        let lock = Lock::new(1);
        let [first, second, third, late] = [(); 4].map(|()| task());
        assert_eq!(asks(&lock, &first), "has it");
        assert_eq!(
            asks(&lock, &first),
            "this task already has this lock, so it would wait for itself forever"
        );
        assert_eq!(asks(&lock, &second), "waits");
        assert_eq!(asks(&lock, &third), "waits");
        assert_eq!(lock.release(first.task).len(), 1);
        assert_eq!((is_woken(&second), is_woken(&third)), (true, false));
        // The second one did not run yet, and has the place already.
        assert_eq!(asks(&lock, &late), "waits");
        assert_eq!(lock.release(second.task).len(), 1);
        assert_eq!((is_woken(&third), is_woken(&late)), (true, false));
    }

    // [EFF-36], [EFF-47]
    #[test]
    fn a_task_that_was_cancelled_while_it_waited_gets_no_place() {
        let lock = Lock::new(1);
        let [first, second, third] = [(); 3].map(|()| task());
        assert_eq!(asks(&lock, &first), "has it");
        assert_eq!(asks(&lock, &second), "waits");
        assert_eq!(asks(&lock, &third), "waits");
        second.cell.hot().cancel = Cancel::Asked;
        // It is woken to stop, and the next one gets the place.
        assert_eq!(lock.release(first.task).len(), 2);
        assert_eq!((is_woken(&second), is_woken(&third)), (true, true));
        assert!(lock.release(second.task).is_empty());
        assert_eq!(asks(&lock, &task()), "waits");
    }
}
