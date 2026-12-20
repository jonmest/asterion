//! The part of a task that changes while it runs and waits, under a lock of its own (EFF-32).
//!
//! A send, a receive, and the wake of the task at the other end of a channel only need this part
//! and the channel, so tasks of `main` on different threads do not wait for each other on the
//! table. A task of `main` that is woken goes to the queue of Tokio at once.
//!
//! Locks are taken in one order: the table, then a channel, then a task. No code takes another
//! lock while it holds the lock of a task.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;

use super::scheduler::{self, Place};
use super::scopes::{Cancel, Reason, State};
use super::{Clock, Id, World, answer, cancelled, with};

/// A task, as the threads that wake it see it.
pub(super) struct Cell {
    pub(super) id: Id,
    pub(super) scheduler: Id,
    pub(super) clock: Clock,
    /// How many tasks of its scheduler run on a thread or are about to, with the clock of the
    /// machine.
    pub(super) active: Arc<AtomicU64>,
    hot: Mutex<Hot>,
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
    /// The channel that gave it a value while it was ready (EFF-23).
    pub(super) handed: Option<Id>,
    /// A panic that the task has when it goes on, in its own code, so that a `catch_panic` around
    /// it gets the panic (MOD-30).
    pub(super) pending: Option<&'static str>,
    /// Whether its code runs on a thread now, or is about to. A task of `main` that is woken while
    /// its code still runs, before it was put aside, goes on once it stopped running, and not on
    /// two threads.
    pub(super) thread: Thread,
    /// The fiber that it runs on, once it started: also the stop signal that cancels it, which
    /// only it has.
    pub(super) fiber: u64,
}

/// Whether the code of a task runs on a thread now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Thread {
    Off,
    /// It is in the queue of Tokio.
    Queued,
    On,
}

/// A task that became ready, which its scheduler has yet to run: one of a simulation goes into its
/// line, and one of `main` into the queue of Tokio.
pub(super) struct Woken {
    cell: Arc<Cell>,
    place: Place,
}

impl Cell {
    pub(super) fn new(id: Id, scheduler: Id, clock: Clock, active: Arc<AtomicU64>) -> Arc<Cell> {
        Arc::new(Cell {
            id,
            scheduler,
            clock,
            active,
            hot: Mutex::new(Hot {
                state: State::Ready,
                answer: answer(0),
                answer_results: Results::Numbers,
                cancel: Cancel::No,
                defers: 0,
                handed: None,
                pending: None,
                thread: Thread::Off,
                fiber: 0,
            }),
        })
    }

    /// Locks what changes.
    pub(super) fn hot(&self) -> MutexGuard<'_, Hot> {
        self.hot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stops the task at its next operation of `Async` if it was cancelled: gives back its signal.
    pub(super) fn stop_if_cancelled(&self) -> Option<Pair> {
        let mut hot = self.hot();
        if hot.cancel != Cancel::Asked || hot.defers > 0 {
            return None;
        }
        hot.cancel = Cancel::Unwinding;
        Some(cancelled(hot.fiber))
    }

    /// Makes the task ready with an answer that is a number if it waits, and gives it back if it
    /// has to be scheduled.
    pub(super) fn wake(self: &Arc<Cell>, answer: Pair) -> Option<Woken> {
        self.wake_at(answer, Results::Numbers, Place::Back)
            .unwrap_or_default()
    }

    /// Makes the task ready with an answer if it waits, with the place in the line of a
    /// simulation, and gives it back if it has to be scheduled. A task that does not wait gets
    /// nothing: then the answer comes back, for the caller to let go of.
    pub(super) fn wake_at(
        self: &Arc<Cell>,
        answer: Pair,
        results: Results,
        place: Place,
    ) -> Result<Option<Woken>, Pair> {
        let mut hot = self.hot();
        if !matches!(hot.state, State::Waiting(_)) {
            return Err(answer);
        }
        hot.state = State::Ready;
        hot.answer = answer;
        hot.answer_results = results;
        Ok(self.queue(&mut hot, place))
    }

    /// The task, which became ready, if it has to be scheduled. A task of `main` whose code runs
    /// goes on once it stopped, and one that is in the queue of Tokio is there once.
    pub(super) fn queue(self: &Arc<Cell>, hot: &mut Hot, place: Place) -> Option<Woken> {
        if self.clock == Clock::Real {
            if hot.thread != Thread::Off {
                return None;
            }
            hot.thread = Thread::Queued;
        }
        Some(Woken {
            cell: Arc::clone(self),
            place,
        })
    }

    /// Notes that the task waits.
    pub(super) fn waits(&self, reason: Reason) {
        self.hot().state = State::Waiting(reason);
    }

    /// Notes that the task waits, unless it was cancelled: then it gets its stop signal instead.
    /// Both under one lock, so that a cancel either finds it waiting or makes it stop here.
    pub(super) fn waits_unless_cancelled(&self, reason: Reason) -> Result<(), Pair> {
        let mut hot = self.hot();
        if hot.cancel == Cancel::Asked && hot.defers == 0 {
            hot.cancel = Cancel::Unwinding;
            return Err(cancelled(hot.fiber));
        }
        hot.state = State::Waiting(reason);
        Ok(())
    }

    /// After the task got its answer: notes whether it is its stop signal, and gives back a panic
    /// that it has to raise instead.
    pub(super) fn answered(&self, answer: Pair) -> Option<&'static str> {
        let mut hot = self.hot();
        if answer.status != 0 && answer.status == hot.fiber {
            hot.cancel = Cancel::Unwinding;
        }
        hot.pending.take()
    }

    /// The stop signal of the task, 0 before it started.
    pub(super) fn signal(&self) -> u64 {
        self.hot().fiber
    }
}

/// Gives tasks that were woken to their schedulers, when the table is not locked.
pub(super) fn schedule(woken: Vec<Woken>) {
    let mut simulated = Vec::new();
    for task in woken {
        match task.cell.clock {
            Clock::Real => run_real(&task.cell),
            Clock::Simulated => simulated.push(task),
        }
    }
    if !simulated.is_empty() {
        with(|world| schedule_in(world, simulated));
    }
}

/// Gives tasks that were woken to their schedulers, while the table is locked.
pub(super) fn schedule_in(world: &mut World, woken: Vec<Woken>) {
    for task in woken {
        match task.cell.clock {
            Clock::Real => run_real(&task.cell),
            Clock::Simulated => {
                let cell = &task.cell;
                scheduler::line_up(world, cell.scheduler, cell.id, task.place);
            }
        }
    }
}

/// Hands a task of `main` that was queued to a thread of Tokio.
fn run_real(cell: &Arc<Cell>) {
    cell.active.fetch_add(1, Ordering::AcqRel);
    scheduler::spawn(Arc::clone(cell));
}
