//! A task, with what changes while it runs and waits under a lock of its own (EFF-32).
//!
//! Starting a task, running it, and its end, as long as nothing waits for it and it does not fail,
//! only need this lock and those of its scope, so tasks of `main` on different threads do not wait
//! for each other on the table. Neither do a send, a receive, and the wake of the task at the other
//! end of a channel. A task of `main` that is woken goes into the line of the thread at once.
//!
//! Locks are taken in one order: the table, then a scope, then a channel, then a task. No code
//! takes another lock while it holds the lock of a task, except a part of `registry`.

use std::mem;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use asterion_runtime_fibers::fibers::{Caught, Results};
use asterion_runtime_fibers::frames::Frame;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::kept::{self, Keeping};
use super::scheduler::{self, Place};
use super::scopes::{Cancel, Code, Outcome, Reason, Scope, State};
use super::waiting::deliver::Outside;
use super::{Clock, Id, World, answer, cancelled, with};

/// A task.
pub(super) struct Cell {
    pub(super) id: Id,
    pub(super) scheduler: Id,
    pub(super) clock: Clock,
    /// What the tasks of its scheduler count together, if it has no scope, which has them as well.
    own_counts: Option<Arc<Counts>>,
    /// The scope that it belongs to; none for the first task of a scheduler.
    pub(super) scope: Option<Arc<Scope>>,
    /// Its number for the message of EFF-43: 0 for the first task, which the body of a scope
    /// shares with the task that opened it.
    pub(super) number: u64,
    /// Whether its result is an object.
    pub(super) results: Results,
    /// Whether it runs inside of `catch_panic`, so that its panic unwinds to its scope (MOD-30).
    pub(super) caught: Caught,
    /// Whether it was ever asked to cancel, which `hot` says more about: most operations of
    /// `Async` look here first, and take the lock only when it was.
    asked: AtomicBool,
    /// The nearest task above it that kept something for the tasks below it when it was made.
    pub(super) kept_by: Option<Arc<Cell>>,
    /// Whether it keeps something for the tasks below it (`kept`). Only the task itself says so and asks for it.
    pub(super) keeps: AtomicBool,
    /// The turn that its code took last, or 0 (EFF-33), while another task is the innermost one of the thread or none is.
    /// Only the task itself uses it.
    pub(super) turns: AtomicU64,
    hot: Mutex<Hot>,
}

/// What the tasks of a scheduler share without the table: when it started, and what they count
/// together.
pub(super) struct Counts {
    /// When it started, for a real clock.
    pub(super) started: Instant,
    /// With the clock of the machine: how many of its tasks run on a thread or are about to, and
    /// how many waits for work outside of the program are not over. Only the task that waits
    /// counts its wait, and it does so while it runs, so this is 0 only when no task runs and no
    /// work can wake one: then only a timer can.
    pub(super) busy: AtomicU64,
    /// How many tasks `spawn` started, which numbers them (EFF-43).
    pub(super) spawned: AtomicU64,
    /// The call that started it, and that waits until its first task ends.
    opener: Frame,
}

impl Counts {
    /// What a scheduler that starts now for the call `opener` shares.
    pub(super) fn new(opener: Frame) -> Counts {
        Counts {
            started: Instant::now(),
            busy: AtomicU64::new(0),
            spawned: AtomicU64::new(0),
            opener,
        }
    }
}

/// The scheduler of a new task, with what it needs of it.
#[derive(Clone)]
pub(super) struct Origin {
    pub(super) scheduler: Id,
    pub(super) clock: Clock,
    pub(super) counts: Arc<Counts>,
}

/// What a new task is.
pub(crate) struct NewTask {
    pub(crate) scope: Option<Arc<Scope>>,
    /// Its number for the message of EFF-43.
    pub(crate) number: u64,
    pub(crate) code: Code,
    /// Whether its result is an object.
    pub(crate) results: Results,
    pub(crate) caught: Caught,
    /// Whether an object of the program refers to it.
    pub(crate) held: bool,
}

/// Where a task stops that is cancelled.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stops {
    AtNextOperation,
    /// It was cancelled in deferred code, and stops where that ends.
    AfterDefers,
}

/// What changes while a task runs and waits.
pub(super) struct Hot {
    pub(super) state: State,
    /// What it gets when it goes on, and whether that is an object.
    pub(super) answer: Pair,
    pub(super) answer_results: Results,
    pub(super) cancel: Cancel,
    /// How deep in deferred code with effects it is, where it is not cancelled.
    pub(super) defers: u32,
    /// Where it stops if it is cancelled.
    pub(super) stops: Stops,
    /// The channel that gave it a value while it was ready (EFF-23), or 0.
    pub(super) handed: Id,
    /// Whether the task panics when it goes on, in its own code, so that a `catch_panic` around it
    /// gets the panic (MOD-30).
    pub(super) pending: Pending,
    /// Whether its code runs on a thread now, or is about to. A task of `main` that is woken while
    /// its code still runs, before it was put aside, goes on once it stopped running, and not on
    /// two threads.
    pub(super) thread: Thread,
    /// The fiber that it runs on, once it started: also the stop signal that cancels it, which
    /// only it has.
    pub(super) fiber: u64,
    pub(super) code: Code,
    /// The scope that it waits for, or 0.
    pub(super) child: Id,
    /// The tasks that wait for it.
    pub(super) waiters: Vec<Arc<Cell>>,
    /// How it ended, while an object of the program refers to it.
    pub(super) outcome: Option<Outcome>,
    /// Whether an object of the program refers to it.
    pub(super) held: bool,
    /// The work outside of the program that it waits for.
    pub(super) outside: Option<Arc<dyn Outside>>,
    /// What the runtime library keeps with it (`kept`).
    pub(super) kept: Keeping,
}

/// Whether a task panics when it goes on. One word less than the message, which keeps a task in the
/// blocks that a thread keeps for objects of up to 256 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pending {
    No,
    /// It waited for a task that has no result.
    WaitedOnCancelled,
    WaitedOnFailed,
}

impl Pending {
    /// The message of the panic.
    pub(super) fn message(self) -> Option<&'static str> {
        match self {
            Pending::No => None,
            Pending::WaitedOnCancelled => Some("waited for a task that was cancelled"),
            Pending::WaitedOnFailed => Some("waited for a task that failed"),
        }
    }
}

/// Whether the code of a task runs on a thread now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Thread {
    Off,
    /// It is in a line of the threads.
    Queued,
    On,
}

/// A task that became ready, which its scheduler has yet to run: one of a simulation goes into its
/// line, and one of `main` into that of a thread.
pub(super) struct Woken {
    cell: Arc<Cell>,
    place: Place,
}

impl Hot {
    /// Stops the task if it was cancelled and runs no deferred code: gives back its signal. Whoever
    /// notes that the task waits asks under the same lock, so that a cancel either finds what it waits
    /// for or stops it here.
    pub(super) fn stop(&mut self) -> Option<Pair> {
        if self.cancel != Cancel::Asked || self.defers > 0 {
            return None;
        }
        self.cancel = Cancel::Unwinding;
        Some(cancelled(self.fiber))
    }
}

impl Cell {
    /// A new task with the number `id`, which is ready to start.
    pub(super) fn new(id: Id, origin: &Origin, new: NewTask) -> Arc<Cell> {
        Arc::new(Cell {
            id,
            scheduler: origin.scheduler,
            clock: origin.clock,
            own_counts: new.scope.is_none().then(|| Arc::clone(&origin.counts)),
            scope: new.scope,
            number: new.number,
            results: new.results,
            caught: new.caught,
            asked: AtomicBool::new(false),
            kept_by: kept::kept_by_new(),
            keeps: AtomicBool::new(false),
            turns: AtomicU64::new(0),
            hot: Mutex::new(Hot {
                state: State::Ready,
                answer: answer(0),
                answer_results: Results::Numbers,
                cancel: Cancel::No,
                defers: 0,
                stops: Stops::AtNextOperation,
                handed: 0,
                pending: Pending::No,
                thread: Thread::Off,
                fiber: 0,
                code: new.code,
                child: 0,
                waiters: Vec::new(),
                outcome: None,
                held: new.held,
                outside: None,
                kept: Keeping::default(),
            }),
        })
    }

    /// What the tasks of its scheduler count together.
    pub(super) fn counts(&self) -> &Arc<Counts> {
        let of_scope = self.scope.as_ref().map(|scope| &scope.origin.counts);
        of_scope
            .or(self.own_counts.as_ref())
            .unwrap_or_else(|| failure::panic("a task without a scheduler"))
    }

    /// The call that waits until it ends, for the calls that a panic lists (MODE-42): the one that
    /// opened its scope, or that started its scheduler.
    pub(super) fn opener(&self) -> Frame {
        match &self.scope {
            Some(scope) => scope.opener,
            None => self.counts().opener,
        }
    }

    /// The task that opened the scope whose body this one is, if both run on one fiber: the body until
    /// it ends, and the other one waits for it.
    pub(super) fn on_fiber_of(&self) -> Option<&Cell> {
        let scope = self.scope.as_deref()?;
        let parent = scope.on_fiber_of.as_deref()?;
        (scope.body == self.id).then_some(parent)
    }

    /// Its scheduler, for a task that it starts.
    pub(super) fn origin(&self) -> Origin {
        Origin {
            scheduler: self.scheduler,
            clock: self.clock,
            counts: Arc::clone(self.counts()),
        }
    }

    /// Locks what changes.
    pub(super) fn hot(&self) -> MutexGuard<'_, Hot> {
        self.hot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks the task to cancel, under its lock.
    pub(super) fn ask_to_cancel(&self, hot: &mut Hot) {
        hot.cancel = Cancel::Asked;
        self.asked.store(true, Ordering::Release);
    }

    /// Whether the task was ever asked to stop.
    pub(super) fn is_asked(&self) -> bool {
        self.asked.load(Ordering::Acquire)
    }

    /// Stops the task at its next operation of `Async` if it was cancelled: gives back its signal.
    pub(super) fn stop_if_cancelled(&self) -> Option<Pair> {
        // A cancel that comes after this look finds the task waiting, or running until its next
        // operation, as one after the lock would.
        if !self.asked.load(Ordering::Acquire) {
            return None;
        }
        self.hot().stop()
    }

    /// Stops the task where its deferred code ends if it was cancelled in there: gives back its signal.
    /// One that was cancelled before stops at its next operation, as it does without deferred code.
    pub(super) fn stop_after_defers(&self) -> Option<Pair> {
        if !self.asked.load(Ordering::Acquire) || self.hot().stops != Stops::AfterDefers {
            return None;
        }
        self.stop_if_cancelled()
    }

    /// Makes the task ready with an answer that is a number if it waits, and gives it back if it
    /// has to be scheduled.
    pub(super) fn wake_owned(self: Arc<Cell>, answer: Pair) -> Option<Woken> {
        self.wake_at_owned(answer, Results::Numbers, Place::Back)
            .unwrap_or_default()
    }

    /// Makes the task ready with an answer if it waits, with the place in the line of a
    /// simulation, and gives it back if it has to be scheduled. A task that does not wait gets
    /// nothing: then the answer comes back, for the caller to let go of.
    pub(super) fn wake_at_owned(
        self: Arc<Cell>,
        answer: Pair,
        results: Results,
        place: Place,
    ) -> Result<Option<Woken>, Pair> {
        let place = {
            let mut hot = self.hot();
            if !matches!(hot.state, State::Waiting(_)) {
                return Err(answer);
            }
            prepare(&mut hot, answer, results);
            self.queue_place(&mut hot, place)
        };
        Ok(place.map(|place| Woken { cell: self, place }))
    }

    /// Makes the task ready with the answer that `answer` gives, unless it gives none because the task
    /// waits for something else. For whoever wakes a task without the table: a cancel can have woken
    /// it since the caller learned that it waits, and its deferred code can wait for something of its
    /// own by now. So this looks and wakes under one lock.
    pub(super) fn wake_if(
        self: &Arc<Cell>,
        answer: impl FnOnce(&mut Hot) -> Option<(Pair, Results)>,
    ) -> Option<Woken> {
        let mut hot = self.hot();
        let (answer, results) = answer(&mut hot)?;
        self.go_on(&mut hot, answer, results, Place::Back)
    }

    /// The same, with the reference to the task that the caller already has. Gives back whether
    /// `answer` woke it, and the task if it has to be scheduled.
    pub(super) fn wake_if_owned(
        self: Arc<Cell>,
        answer: impl FnOnce(&mut Hot) -> Option<(Pair, Results)>,
    ) -> (bool, Option<Woken>) {
        let place = {
            let mut hot = self.hot();
            let Some((answer, results)) = answer(&mut hot) else {
                return (false, None);
            };
            prepare(&mut hot, answer, results);
            self.queue_place(&mut hot, Place::Back)
        };
        let woken = place.map(|place| Woken { cell: self, place });
        (true, woken)
    }

    /// Makes the task ready, which waits, with an answer.
    fn go_on(
        self: &Arc<Cell>,
        hot: &mut Hot,
        answer: Pair,
        results: Results,
        place: Place,
    ) -> Option<Woken> {
        prepare(hot, answer, results);
        self.queue(hot, place)
    }

    /// The task, which became ready, if it has to be scheduled. A task of `main` whose code runs
    /// goes on once it stopped, and one that is in a line of the threads is there once. One that was woken runs
    /// before all else, because what it needs is still in the cache. Those that start run in the order in which
    /// they were started.
    pub(super) fn queue(self: &Arc<Cell>, hot: &mut Hot, place: Place) -> Option<Woken> {
        let place = self.queue_place(hot, place)?;
        Some(Woken {
            cell: Arc::clone(self),
            place,
        })
    }

    /// The same for a task whose reference the caller already has.
    pub(super) fn queue_owned(self: Arc<Cell>, place: Place) -> Option<Woken> {
        let place = {
            let mut hot = self.hot();
            self.queue_place(&mut hot, place)?
        };
        Some(Woken { cell: self, place })
    }

    /// Where a ready task goes in a line, if it has to be put there.
    fn queue_place(&self, hot: &mut Hot, place: Place) -> Option<Place> {
        if self.clock == Clock::Real {
            if hot.thread != Thread::Off {
                return None;
            }
            hot.thread = Thread::Queued;
        }
        let is_woken = self.clock == Clock::Real && hot.fiber != 0;
        Some(if is_woken { Place::Front } else { place })
    }

    /// Notes that the task waits.
    pub(super) fn waits(&self, reason: Reason) {
        self.hot().state = State::Waiting(reason);
    }

    /// Notes that the task waits, unless it was cancelled: then it gets its stop signal instead.
    /// Both under one lock, so that a cancel either finds it waiting or makes it stop here.
    pub(super) fn waits_unless_cancelled(&self, reason: Reason) -> Result<(), Pair> {
        let mut hot = self.hot();
        if let Some(stop) = hot.stop() {
            return Err(stop);
        }
        hot.state = State::Waiting(reason);
        Ok(())
    }

    /// After the task got its answer: notes whether it is its stop signal. It waits for nothing any more. The task has the value of a channel now, so a
    /// cancel no longer gives it back.
    pub(super) fn answered(&self, answer: Pair) -> Answered {
        let mut hot = self.hot();
        if answer.status != 0 && answer.status == hot.fiber {
            hot.cancel = Cancel::Unwinding;
        }
        hot.outside = None;
        let handed = mem::replace(&mut hot.handed, 0);
        Answered {
            message: mem::replace(&mut hot.pending, Pending::No).message(),
            handed: (handed != 0).then_some(hot.answer_results),
        }
    }
}

/// What a task learns with its answer.
pub(super) struct Answered {
    /// A panic that it has to raise instead.
    pub(super) message: Option<&'static str>,
    /// If a channel handed it the answer: whether that is an object.
    pub(super) handed: Option<Results>,
}

/// Makes a task that waits ready to go on with an answer.
fn prepare(hot: &mut Hot, answer: Pair, results: Results) {
    hot.state = State::Ready;
    hot.answer = answer;
    hot.answer_results = results;
}

/// Gives tasks that were woken to their schedulers, when the table is not locked.
pub(super) fn schedule(woken: impl IntoIterator<Item = Woken>) {
    let mut first = None;
    let mut others = Vec::new();
    for task in woken {
        match task.cell.clock {
            Clock::Real => run_real(task),
            Clock::Simulated => {
                if first.is_none() {
                    first = Some(task);
                } else {
                    others.push(task);
                }
            }
        }
    }
    if let Some(first) = first {
        if others.is_empty() {
            with(|world| schedule_in(world, Some(first)));
        } else {
            with(|world| schedule_in(world, Some(first).into_iter().chain(others)));
        }
    }
}

/// Gives tasks that were woken to their schedulers, while the table is locked.
pub(super) fn schedule_in(world: &mut World, woken: impl IntoIterator<Item = Woken>) {
    for task in woken {
        match task.cell.clock {
            Clock::Real => run_real(task),
            Clock::Simulated => {
                let cell = &task.cell;
                scheduler::line_up(world, cell.scheduler, cell.id, task.place);
            }
        }
    }
}

/// Hands a task of `main` that was queued to a thread.
fn run_real(task: Woken) {
    task.cell.counts().busy.fetch_add(1, Ordering::AcqRel);
    scheduler::hand_on(task.cell, task.place);
}

#[cfg(test)]
mod tests {
    use std::mem::size_of;

    use super::Cell;

    // The allocator keeps blocks of at most 256 bytes for the tasks that come and go.
    // [EFF-32]
    #[test]
    fn a_task_fits_in_the_small_blocks_that_the_allocator_keeps() {
        assert!(
            size_of::<Cell>() <= 256,
            "a task is {} bytes, which is more than 256",
            size_of::<Cell>()
        );
    }
}
