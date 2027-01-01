//! Locks, which let one task at a time run code under them, or as many as they have places (EFF-47).
//!
//! Each lock has a lock of its own, and its object points to it, so taking and freeing a place does not lock the table.
//! The table has them only to find those of a task that panicked. A place that is freed goes directly to the task that
//! has waited longest, because tasks get their turn in the order in which they came.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;

use super::super::cells::{self, Cell, Woken};
use super::super::scopes::{self, Cancel, Reason, State};
use super::super::{Id, Running, World, answer, cancelled, channels, registry};

/// The bit of the state of a one-place lock that says that a task waits for it, or is being put
/// there. The other bits are the number of the task that has the place, plus one; 0 is free.
const WAITERS: u64 = 1 << 63;
const HOLDER: u64 = !WAITERS;

/// The state of a one-place lock with `holder` having its place.
fn encoded(holder: Id) -> u64 {
    holder.wrapping_add(1) & HOLDER
}

/// The task that has the place of a one-place lock, if one has it.
fn holder_of(state: u64) -> Option<Id> {
    let held = state & HOLDER;
    (held != 0).then(|| held.wrapping_sub(1))
}

/// A lock.
pub(crate) struct Lock {
    pub(crate) id: Id,
    /// How many tasks run code under it at the same time.
    places: usize,
    /// For a lock with one place: who has it, and whether tasks wait for it. Taking and giving it
    /// alone needs no lock of its own then.
    state: AtomicU64,
    inner: Mutex<Inner>,
}

/// What changes in a lock.
#[derive(Default)]
struct Inner {
    /// The tasks that run code under it; 0 for `main` outside of any task.
    holders: Vec<Id>,
    /// The tasks that wait for it, in the order in which they came.
    waiters: VecDeque<Arc<Cell>>,
}

/// What a lock's release woke, mostly at most one task.
#[must_use]
#[derive(Default)]
pub(crate) struct WokenList {
    first: Option<Woken>,
    others: Vec<Woken>,
}

impl WokenList {
    fn push(&mut self, woken: Option<Woken>) {
        let Some(woken) = woken else {
            return;
        };
        if self.first.is_none() {
            self.first = Some(woken);
        } else {
            self.others.push(woken);
        }
    }

    pub(crate) fn len(&self) -> usize {
        usize::from(self.first.is_some()) + self.others.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.first.is_none() && self.others.is_empty()
    }

    pub(crate) fn schedule(self) {
        if self.first.is_none() && self.others.is_empty() {
            return;
        }
        cells::schedule(self.first.into_iter().chain(self.others));
    }

    pub(crate) fn schedule_in(self, world: &mut World) {
        if self.first.is_none() && self.others.is_empty() {
            return;
        }
        cells::schedule_in(world, self.first.into_iter().chain(self.others));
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
    /// It panics with this message, once the lock is let go of.
    Panics(&'static str),
}

impl Lock {
    pub(crate) fn new(places: usize) -> Arc<Lock> {
        Arc::new(Lock {
            id: registry::next(),
            places,
            state: AtomicU64::new(0),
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
        if self.places == 1 {
            self.acquire_one(running, holder, without)
        } else {
            self.acquire_many(running, holder, without)
        }
    }

    /// Takes the one place without the lock of the lock when it is free and nothing else happens.
    fn acquire_one(
        &self,
        running: Option<&Running>,
        holder: Id,
        without: Without,
    ) -> Acquired {
        let seed = encoded(holder);
        if self.state.load(Ordering::Acquire) == 0 {
            if let Some(running) = running
                && let Some(stop) = running.cell.stop_if_cancelled()
            {
                return Acquired::Stopped(stop);
            }
            if self
                .state
                .compare_exchange(0, seed, Ordering::Acquire, Ordering::Acquire)
                .is_ok()
            {
                return Acquired::Now;
            }
        }
        self.acquire_one_slow(running, holder, without)
    }

    /// Takes the one place, or waits for it, under the lock of the lock.
    fn acquire_one_slow(
        &self,
        running: Option<&Running>,
        holder: Id,
        without: Without,
    ) -> Acquired {
        let mut inner = self.inner();
        let seed = encoded(holder);
        loop {
            let seen = self.state.load(Ordering::Acquire);
            if let Some(current) = holder_of(seen)
                && has_place_one(current, running, holder)
            {
                return Acquired::Panics(
                    "this task already has this lock, so it would wait for itself forever",
                );
            }
            if let Some(running) = running
                && let Some(stop) = running.cell.stop_if_cancelled()
            {
                return Acquired::Stopped(stop);
            }
            if seen & HOLDER == 0 {
                if self
                    .state
                    .compare_exchange(seen, seed, Ordering::Acquire, Ordering::Acquire)
                    .is_ok()
                {
                    return Acquired::Now;
                }
                continue;
            }
            if without == Without::GoesOn {
                return Acquired::Full;
            }
            let Some(running) = running else {
                return Acquired::Panics(channels::STUCK);
            };
            let had_waiters = !inner.waiters.is_empty();
            let previous = self.state.fetch_or(WAITERS, Ordering::AcqRel);
            if previous & HOLDER == 0 {
                if self
                    .state
                    .compare_exchange(
                        previous | WAITERS,
                        seed,
                        Ordering::Acquire,
                        Ordering::Acquire,
                    )
                    .is_ok()
                {
                    return Acquired::Now;
                }
                continue;
            }
            if let Err(stop) = running.cell.waits_unless_cancelled(Reason::Lock(self.id)) {
                if !had_waiters && inner.waiters.is_empty() {
                    let _ = self.state.fetch_and(!WAITERS, Ordering::AcqRel);
                }
                return Acquired::Stopped(stop);
            }
            scopes::suspended_cell(&running.cell);
            inner.waiters.push_back(Arc::clone(&running.cell));
            return Acquired::Later;
        }
    }

    /// The same for a lock with more than one place.
    fn acquire_many(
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
        inner.waiters.push_back(Arc::clone(&running.cell));
        Acquired::Later
    }

    /// Frees the place that the task has, and gives it to the first task that waits for one, which has to be scheduled
    /// then.
    pub(crate) fn release(&self, holder: Id) -> WokenList {
        if self.places == 1 {
            self.release_one(holder)
        } else {
            self.release_many(holder)
        }
    }

    /// Frees the one place without the lock of the lock when nobody waits for it.
    fn release_one(&self, holder: Id) -> WokenList {
        let mut woken = WokenList::default();
        let held = encoded(holder);
        let seen = self.state.load(Ordering::Acquire);
        if seen & HOLDER != held {
            return woken;
        }
        if seen & WAITERS == 0
            && self
                .state
                .compare_exchange(seen, 0, Ordering::Release, Ordering::Acquire)
                .is_ok()
        {
            return woken;
        }
        let mut inner = self.inner();
        if self.state.load(Ordering::Acquire) & HOLDER != held {
            return woken;
        }
        let mut next = None;
        while let Some(waiter) = inner.waiters.pop_front() {
            let waiter_id = waiter.id;
            let mut gets = false;
            let (_, woke) = waiter.wake_if_owned(|hot| {
                if !matches!(hot.state, State::Waiting(Reason::Lock(lock)) if lock == self.id) {
                    return None;
                }
                if hot.cancel == Cancel::Asked && hot.defers == 0 {
                    return Some((cancelled(hot.fiber), Results::Numbers));
                }
                gets = true;
                Some((answer(0), Results::Numbers))
            });
            woken.push(woke);
            if gets {
                next = Some(waiter_id);
                break;
            }
        }
        let waiters = if inner.waiters.is_empty() { 0 } else { WAITERS };
        self.state
            .store(next.map_or(0, encoded) | waiters, Ordering::Release);
        woken
    }

    /// The same for a lock with more than one place.
    fn release_many(&self, holder: Id) -> WokenList {
        let mut woken = WokenList::default();
        let mut inner = self.inner();
        let Some(place) = inner.holders.iter().position(|held| *held == holder) else {
            return woken;
        };
        inner.holders.swap_remove(place);
        while let Some(waiter) = inner.waiters.pop_front() {
            let waiter_id = waiter.id;
            let mut gets = false;
            let (_, woke) = waiter.wake_if_owned(|hot| {
                if !matches!(hot.state, State::Waiting(Reason::Lock(lock)) if lock == self.id) {
                    return None;
                }
                if hot.cancel == Cancel::Asked && hot.defers == 0 {
                    return Some((cancelled(hot.fiber), Results::Numbers));
                }
                gets = true;
                Some((answer(0), Results::Numbers))
            });
            woken.push(woke);
            if gets {
                inner.holders.push(waiter_id);
                break;
            }
        }
        woken
    }

    /// Whether the task has a place.
    fn holds(&self, holder: Id) -> bool {
        if self.places == 1 {
            holder_of(self.state.load(Ordering::Acquire)) == Some(holder)
        } else {
            self.inner().holders.contains(&holder)
        }
    }

    /// Takes a task that is cancelled out of the line.
    pub(crate) fn unhook(&self, task: Id) {
        let mut inner = self.inner();
        // Those who are cancelled together stand at the front, one after the other.
        if let Some(place) = inner.waiters.iter().position(|waiter| waiter.id == task) {
            inner.waiters.remove(place);
        }
        if self.places == 1
            && inner.waiters.is_empty()
            && self.state.load(Ordering::Acquire) & HOLDER != 0
        {
            let _ = self.state.fetch_and(!WAITERS, Ordering::AcqRel);
        }
    }
}

/// Whether the task has the one place already, through its own task or the task whose fiber it
/// runs on.
fn has_place_one(current: Id, running: Option<&Running>, holder: Id) -> bool {
    if current == holder {
        return true;
    }
    let Some(running) = running else {
        return false;
    };
    let Some(scope) = &running.cell.scope else {
        // The first task of `main` belongs to the code of `main` outside of any task.
        return current == 0;
    };
    if scope.body != running.cell.id {
        return false;
    }
    let mut parent = scope.parent;
    loop {
        if parent == current {
            return true;
        }
        let Some(body) = registry::task(parent) else {
            return false;
        };
        parent = match &body.scope {
            Some(scope) if scope.body == body.id => scope.parent,
            Some(_) => return false,
            None => 0,
        };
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
        .filter(|lock| lock.holds(holder))
        .map(Arc::clone)
        .collect();
    for lock in held {
        lock.release(holder).schedule_in(world);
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

    // [EFF-47]
    #[test]
    fn many_threads_take_one_place_together_without_losing_it() {
        use std::hint;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Barrier;
        use std::thread;

        use super::super::super::cells::{Cell, Counts, NewTask, Origin};
        use super::super::super::scopes::{Code, State};
        use super::super::super::{Clock, Running, registry};
        use super::{Acquired, Lock, Without};

        const THREADS: usize = 4;
        const LOOPS: usize = 500;
        let lock = Arc::new(Lock::new(1));
        let inside = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(THREADS));
        let mut handles = Vec::new();
        for _ in 0..THREADS {
            let lock = Arc::clone(&lock);
            let inside = Arc::clone(&inside);
            let barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                let origin = Origin {
                    scheduler: 0,
                    clock: Clock::Simulated,
                    counts: Arc::new(Counts::new(Frame::here())),
                };
                let cell = Cell::new(
                    registry::next(),
                    &origin,
                    NewTask {
                        scope: None,
                        number: 0,
                        code: Code::Started,
                        results: Results::Numbers,
                        caught: Caught::No,
                        held: false,
                    },
                );
                cell.hot().state = State::Running;
                registry::add_task(&cell);
                let task = cell.id;
                let running = Running {
                    scheduler: 0,
                    task,
                    clock: Clock::Simulated,
                    cell,
                };
                barrier.wait();
                for _ in 0..LOOPS {
                    loop {
                        match lock.acquire(Some(&running), task, Without::GoesOn) {
                            Acquired::Now => break,
                            Acquired::Full => hint::spin_loop(),
                            Acquired::Later | Acquired::Stopped(_) | Acquired::Panics(_) => {
                                panic!("a one-place lock gave an unexpected answer")
                            }
                        }
                    }
                    assert_eq!(inside.fetch_add(1, Ordering::AcqRel), 0);
                    inside.fetch_sub(1, Ordering::AcqRel);
                    let woken = lock.release(task);
                    assert!(woken.is_empty());
                }
                registry::remove_task(task);
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(inside.load(Ordering::Acquire), 0);
        drop(lock);
    }

    // [EFF-47]
    #[test]
    fn many_threads_waiting_for_one_place_all_get_it_in_turn() {
        use std::hint;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Barrier;
        use std::thread;

        use super::super::super::cells::{Cell, Counts, NewTask, Origin};
        use super::super::super::scopes::{Code, State};
        use super::super::super::{Clock, Running, registry};
        use super::{Acquired, HOLDER, Lock, Without, encoded};

        const THREADS: usize = 4;
        const LOOPS: usize = 200;
        let lock = Arc::new(Lock::new(1));
        let inside = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(THREADS));
        let mut handles = Vec::new();
        for _ in 0..THREADS {
            let lock = Arc::clone(&lock);
            let inside = Arc::clone(&inside);
            let barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                let origin = Origin {
                    scheduler: 0,
                    clock: Clock::Simulated,
                    counts: Arc::new(Counts::new(Frame::here())),
                };
                let cell = Cell::new(
                    registry::next(),
                    &origin,
                    NewTask {
                        scope: None,
                        number: 0,
                        code: Code::Started,
                        results: Results::Numbers,
                        caught: Caught::No,
                        held: false,
                    },
                );
                cell.hot().state = State::Running;
                registry::add_task(&cell);
                let task = cell.id;
                let running = Running {
                    scheduler: 0,
                    task,
                    clock: Clock::Simulated,
                    cell,
                };
                barrier.wait();
                for _ in 0..LOOPS {
                    running.cell.hot().state = State::Running;
                    let acquired = lock.acquire(Some(&running), task, Without::Waits);
                    if matches!(acquired, Acquired::Later) {
                        loop {
                            let ready =
                                matches!(running.cell.hot().state, State::Ready);
                            let has =
                                lock.state.load(Ordering::Acquire) & HOLDER == encoded(task);
                            if ready && has {
                                break;
                            }
                            hint::spin_loop();
                        }
                        running.cell.hot().state = State::Running;
                    } else {
                        assert!(matches!(acquired, Acquired::Now));
                    }
                    assert_eq!(inside.fetch_add(1, Ordering::AcqRel), 0);
                    inside.fetch_sub(1, Ordering::AcqRel);
                    drop(lock.release(task));
                }
                registry::remove_task(task);
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(inside.load(Ordering::Acquire), 0);
    }
}
