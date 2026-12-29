//! How the result of work outside of the program comes to the task that waits for it, step by step.
//!
//! A step of the work can take something that comes only once, such as bytes of a connection. So a cancel that comes
//! while a step runs waits for its end: if the step gave the result, the task goes on with it and stops at its next
//! operation of `Async`, and otherwise it stops then. A cancel between two steps stops the task at once.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;

use super::super::answer;
use super::super::cells::{self, Cell, Hot, Woken};
use super::super::running::cancelled;
use super::super::scopes::State;
use super::outside::{Abort, Outcome};

/// What the work and the task that waits for it share.
pub(crate) struct Slot(Mutex<Shared>);

struct Shared {
    result: Option<Outcome>,
    /// Stops the work, once `start` gave it and until the result came.
    abort: Option<Abort>,
    phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The work waits for something itself.
    Waits,
    /// A step of it runs.
    Runs,
    /// A step of it runs, and the task was cancelled meanwhile.
    RunsLast,
    /// The task was cancelled, so nothing takes a result.
    Cancelled,
}

impl Slot {
    pub(crate) fn new() -> Arc<Slot> {
        Arc::new(Slot(Mutex::new(Shared {
            result: None,
            abort: None,
            phase: Phase::Waits,
        })))
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn take_result(&self) -> Option<Outcome> {
        self.lock().result.take()
    }

    /// Keeps what stops the work, unless the result came or the task was cancelled meanwhile: then it
    /// is not needed, or the work stops now.
    pub(super) fn keep_abort(&self, abort: Abort) {
        let late = {
            let mut shared = self.lock();
            if shared.phase == Phase::Cancelled {
                Some(abort)
            } else {
                if shared.result.is_none() {
                    shared.abort = Some(abort);
                }
                None
            }
        };
        if let Some(abort) = late {
            abort();
        }
    }

    /// Takes a task that is cancelled away from the work, and stops the work. Gives back `false` if the result came
    /// already, or if a step runs that can still give it: then the task goes on with it, or stops after the step.
    pub(crate) fn cancel(&self) -> bool {
        let abort = {
            let mut shared = self.lock();
            if shared.result.is_some() {
                return false;
            }
            if matches!(shared.phase, Phase::Runs | Phase::RunsLast) {
                shared.phase = Phase::RunsLast;
                return false;
            }
            shared.phase = Phase::Cancelled;
            shared.abort.take()
        };
        if let Some(abort) = abort {
            abort();
        }
        true
    }
}

/// Gives the result of the work to the task that waits for it. It can be used on any thread.
pub struct Deliver {
    cell: Arc<Cell>,
    slot: Arc<Slot>,
}

impl Deliver {
    pub(super) fn new(cell: &Arc<Cell>, slot: &Arc<Slot>) -> Deliver {
        Deliver {
            cell: Arc::clone(cell),
            slot: Arc::clone(slot),
        }
    }

    /// Begins a step of the work, which runs until this is dropped. Gives `None` if the task was cancelled: then there
    /// is nobody to work for.
    #[must_use]
    pub fn step(&self) -> Option<Step<'_>> {
        let mut shared = self.slot.lock();
        if shared.phase == Phase::Cancelled {
            return None;
        }
        shared.phase = Phase::Runs;
        Some(Step(self))
    }

    /// Whether the task still waits for the result.
    #[must_use]
    pub fn is_wanted(&self) -> bool {
        self.slot.lock().phase != Phase::Cancelled
    }

    /// Gives the result, which nothing takes if the task was cancelled before the last step.
    pub fn give(&self, outcome: Outcome) {
        {
            let mut shared = self.slot.lock();
            if shared.phase == Phase::Cancelled {
                return;
            }
            shared.abort = None;
            shared.result = Some(outcome);
        }
        self.wake(|_| (answer(0), Results::Numbers));
    }

    /// Wakes the task if it still waits for this work.
    fn wake(&self, with: impl FnOnce(&Hot) -> (Pair, Results)) {
        let woken: Option<Woken> = self.cell.wake_if(|hot| {
            let on = hot.outside.as_ref();
            let is_for_this = on.is_some_and(|on| Arc::ptr_eq(on, &self.slot));
            (matches!(hot.state, State::Waiting(_)) && is_for_this).then(|| with(hot))
        });
        cells::schedule(woken.into_iter().collect());
    }
}

/// A step of the work that runs.
pub struct Step<'work>(&'work Deliver);

impl Drop for Step<'_> {
    /// Ends the step. A task that was cancelled meanwhile, and got no result, stops now.
    fn drop(&mut self) {
        let stops = {
            let mut shared = self.0.slot.lock();
            let stops = shared.phase == Phase::RunsLast && shared.result.is_none();
            if stops {
                shared.phase = Phase::Cancelled;
                shared.abort = None;
            } else {
                shared.phase = Phase::Waits;
            }
            stops
        };
        if stops {
            self.0.wake(|hot| (cancelled(hot.fiber), Results::Numbers));
        }
    }
}
