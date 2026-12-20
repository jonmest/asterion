//! Tasks that wait for work outside of the program: the input and output that the threads of
//! Tokio do (decision 0029). This is the one place where the scheduler meets them.
//!
//! A task of `main` that waits for such work is put aside, as for a timer, until the work gives
//! its result to `Deliver`, which is called on any thread and makes the task ready at once, for
//! any thread of Tokio to go on with. Neither waiting nor `Deliver` takes the table: only the lock
//! of the work and that of the task. While the task waits, its scheduler counts the wait as busy,
//! so that it does not end and does not find every task waiting. If the task is cancelled first,
//! `Abort` stops the work, and its result, if one still comes, is dropped.

use std::any::Any;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::{self, Cell};
use super::super::scopes::{Cancel, Reason, State};
use super::super::{Clock, Id, Target, answer, cancel, cancelled, current, suspend, with};

/// The result of work outside of the program.
pub(crate) type Outcome = Box<dyn Any + Send>;

/// Gives the result of the work to the task that waits for it. It can be called on any thread.
pub(crate) type Deliver = Box<dyn FnOnce(Outcome) + Send>;

/// Stops the work, because the task that waits for it was cancelled.
pub(crate) type Abort = Box<dyn FnOnce() + Send>;

/// How waiting for work outside of the program ended.
pub enum Parked {
    /// No task of `main` runs: the caller waits for the work itself.
    Outside,
    /// The work gave its result.
    Done(Outcome),
    /// The task was cancelled: its stop signal (EFF-36).
    Stopped(Pair),
}

/// What the work and the task that waits for it share.
pub(crate) struct Slot(Mutex<Shared>);

struct Shared {
    result: Option<Outcome>,
    /// Stops the work, once `start` gave it and until the result came.
    abort: Option<Abort>,
    /// The task was cancelled, so a result that comes is dropped.
    phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Waits,
    Cancelled,
}

impl Slot {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Puts the task of `main` that runs aside until the work that `start` begins gives its result.
/// `start` gets what gives the result, and gives back what stops the work. It runs without the
/// lock of the table, so the result may come before the task is put aside: then it goes on at once.
pub fn park(start: impl FnOnce(Deliver) -> Abort) -> Parked {
    let Some(running) = current(Target::Real) else {
        return Parked::Outside;
    };
    let slot = Arc::new(Slot(Mutex::new(Shared {
        result: None,
        abort: None,
        phase: Phase::Waits,
    })));
    let busy = &running.cell.counts.busy;
    busy.fetch_add(1, Ordering::AcqRel);
    if let Err(stop) = waits(&running.cell, &slot) {
        busy.fetch_sub(1, Ordering::AcqRel);
        return Parked::Stopped(stop);
    }
    let abort = start(deliver(Arc::clone(&running.cell), Arc::clone(&slot)));
    keep_abort(&slot, abort);
    let answer = suspend(&running);
    running.cell.hot().outside = None;
    // The task runs, so this does not make the count 0.
    busy.fetch_sub(1, Ordering::AcqRel);
    if answer.status != 0 {
        return Parked::Stopped(answer);
    }
    let result = slot.lock().result.take();
    match result {
        Some(result) => Parked::Done(result),
        // A bug of the runtime library, which a `catch_panic` around it catches as well.
        None => Parked::Stopped(failure::raised(
            "a task went on before the work that it waited for ended",
        )),
    }
}

/// Notes that the task waits for the work, unless it was cancelled: then it gets its stop signal
/// instead. Both under the lock of the task, so that a cancel either finds the work or makes the
/// task stop here.
fn waits(cell: &Cell, slot: &Arc<Slot>) -> Result<(), Pair> {
    let mut hot = cell.hot();
    if hot.cancel == Cancel::Asked && hot.defers == 0 {
        hot.cancel = Cancel::Unwinding;
        return Err(cancelled(hot.fiber));
    }
    hot.state = State::Waiting(Reason::Outside);
    hot.outside = Some(Arc::clone(slot));
    Ok(())
}

/// What gives the result of the work to the task, from any thread.
fn deliver(cell: Arc<Cell>, slot: Arc<Slot>) -> Deliver {
    Box::new(move |outcome| {
        let phase = {
            let mut shared = slot.lock();
            shared.abort = None;
            if shared.phase == Phase::Waits {
                shared.result = Some(outcome);
            }
            shared.phase
        };
        // A task that was cancelled may wait for something else by now.
        if phase == Phase::Cancelled {
            return;
        }
        if let Some(woken) = cell.wake(answer(0)) {
            cells::schedule(vec![woken]);
        }
    })
}

/// Keeps what stops the work, unless the result came or the task was cancelled meanwhile: then it
/// is not needed, or the work stops now.
fn keep_abort(slot: &Slot, abort: Abort) {
    let late = {
        let mut shared = slot.lock();
        match (shared.phase, &shared.result) {
            (Phase::Cancelled, _) => Some(abort),
            (Phase::Waits, Some(_)) => None,
            (Phase::Waits, None) => {
                shared.abort = Some(abort);
                None
            }
        }
    };
    if let Some(abort) = late {
        abort();
    }
}

/// Takes a task that is cancelled away from the work that it waits for, and stops the work.
pub(crate) fn unhook(work: &Slot) {
    let abort = {
        let mut shared = work.lock();
        shared.phase = Phase::Cancelled;
        shared.abort.take()
    };
    if let Some(abort) = abort {
        abort();
    }
}

/// The system asks the program to stop (PRG-05): cancels the first task of each scheduler of
/// `main`, so that `main` stops as a task that is cancelled. Gives back whether there was one.
#[must_use]
pub fn stop_main() -> bool {
    with(|world| {
        let roots: Vec<Id> = world
            .schedulers
            .values()
            .filter(|found| found.clock == Clock::Real)
            .map(|found| found.root)
            .collect();
        for root in &roots {
            cancel::cancel_task(world, *root);
        }
        !roots.is_empty()
    })
}

/// Cancels a task from anywhere, as when the client of its request went away (EFF-36).
pub fn cancel_task(task: Id) {
    with(|world| cancel::cancel_task(world, task));
}
