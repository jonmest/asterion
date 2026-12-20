//! Tasks that wait for work outside of the program: the input and output that the threads of
//! Tokio do (decision 0029). This is the one place where the scheduler meets them.
//!
//! A task of `main` that waits for such work is put aside, as for a timer, until the work gives
//! its result to `Deliver`, which is called on any thread and makes the task ready at once, for
//! any thread of Tokio to go on with. It takes only the lock of the work and that of the task, not
//! the table. If the task is cancelled first, `Abort` stops the work, and its result, if one still
//! comes, is dropped.

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::{self, Cell};
use super::super::scopes::Reason;
use super::super::{Clock, Id, Target, World, answer, cancel, current, suspend, with};

/// The result of work outside of the program.
pub(crate) type Outcome = Box<dyn Any + Send>;

/// Gives the result of the work to the task that waits for it. It can be called on any thread.
pub(crate) type Deliver = Box<dyn FnOnce(Outcome) + Send>;

/// Stops the work, because the task that waits for it was cancelled.
pub(crate) type Abort = Box<dyn FnOnce() + Send>;

/// How waiting for work outside of the program ended.
pub(crate) enum Parked {
    /// No task of `main` runs: the caller waits for the work itself.
    Outside,
    /// The work gave its result.
    Done(Outcome),
    /// The task was cancelled: its stop signal (EFF-36).
    Stopped(Pair),
}

/// Work that a task waits for, in the table until the task went on. While it is there, its
/// scheduler has not ended, even if no task runs.
pub(crate) struct Work {
    scheduler: Id,
    slot: Arc<Slot>,
}

/// What the work and the task that waits for it share.
struct Slot(Mutex<Shared>);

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
pub(crate) fn park(start: impl FnOnce(Deliver) -> Abort) -> Parked {
    let Some(running) = current(Target::Real) else {
        return Parked::Outside;
    };
    let slot = Arc::new(Slot(Mutex::new(Shared {
        result: None,
        abort: None,
        phase: Phase::Waits,
    })));
    let begun = with(|world| {
        let id = world.next();
        running.cell.waits_unless_cancelled(Reason::Outside(id))?;
        let work = Work {
            scheduler: running.scheduler,
            slot: Arc::clone(&slot),
        };
        world.outside.insert(id, work);
        Ok(id)
    });
    let id = match begun {
        Ok(id) => id,
        Err(stop) => return Parked::Stopped(stop),
    };
    let abort = start(deliver(Arc::clone(&running.cell), Arc::clone(&slot)));
    keep_abort(&slot, abort);
    let answer = suspend(&running);
    with(|world| world.outside.remove(&id));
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

/// Whether a task of the scheduler waits for work outside of the program.
pub(crate) fn is_waiting(world: &World, scheduler: Id) -> bool {
    world
        .outside
        .values()
        .any(|work| work.scheduler == scheduler)
}

/// Takes a task that is cancelled away from the work that it waits for, and stops the work.
pub(crate) fn unhook(world: &mut World, id: Id) {
    let Some(work) = world.outside.get(&id) else {
        return;
    };
    let abort = {
        let mut shared = work.slot.lock();
        shared.phase = Phase::Cancelled;
        shared.abort.take()
    };
    if let Some(abort) = abort {
        abort();
    }
}

/// The system asks the program to stop (PRG-05): cancels the first task of each scheduler of
/// `main`, so that `main` stops as a task that is cancelled. Gives back whether there was one.
pub(crate) fn stop_main() -> bool {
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
pub(crate) fn cancel_task(task: Id) {
    with(|world| cancel::cancel_task(world, task));
}
