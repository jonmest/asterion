//! How the result of work outside of the program comes to the task that waits for it, step by step.
//!
//! A step of the work can take something that comes only once, such as bytes of a connection. So a cancel that comes
//! while a step runs waits for its end: if the step gave the result, the task goes on with it and stops at its next
//! operation of `Async`, and otherwise it stops then. A cancel between two steps stops the task at once.

use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use asterion_runtime_fibers::fibers::Results;

use super::super::answer;
use super::super::cells::{self, Cell, Woken};
use super::super::running::cancelled;
use super::super::scopes::State;
use super::outside::Abort;

/// Work outside of the program that a task waits for, whatever it gives.
pub(crate) trait Outside: Send + Sync {
    /// Takes a task that is cancelled away from the work, and stops the work. Gives back `false` if the result came
    /// already, or if a step runs that can still give it: then the task goes on with it, or stops after the step.
    fn cancel(&self) -> bool;
}

/// What the work and the task that waits for it share.
pub(crate) struct Slot<T>(Mutex<Shared<T>>);

struct Shared<T> {
    result: Option<T>,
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

impl<T> Slot<T> {
    pub(crate) fn new() -> Arc<Slot<T>> {
        Arc::new(Slot(Mutex::new(Shared {
            result: None,
            abort: None,
            phase: Phase::Waits,
        })))
    }

    fn lock(&self) -> MutexGuard<'_, Shared<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn take_result(&self) -> Option<T> {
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
}

impl<T: Send> Outside for Slot<T> {
    fn cancel(&self) -> bool {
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
pub struct Deliver<T> {
    cell: Arc<Cell>,
    slot: Arc<Slot<T>>,
}

impl<T> Deliver<T> {
    pub(super) fn new(cell: &Arc<Cell>, slot: &Arc<Slot<T>>) -> Deliver<T> {
        Deliver {
            cell: Arc::clone(cell),
            slot: Arc::clone(slot),
        }
    }

    /// Runs a step of the work, and gives the task its result if that came. The work is over then, and also if the
    /// task was cancelled: then there is nobody to work for, and no step runs. A cancel cannot come between the step
    /// and its result, or what the step took would be lost.
    pub fn step(&self, step: impl FnOnce() -> Poll<T>) -> Poll<()> {
        {
            let mut shared = self.slot.lock();
            if shared.phase == Phase::Cancelled {
                return Poll::Ready(());
            }
            shared.phase = Phase::Runs;
        }
        self.end(step())
    }

    /// Gives the result of work without steps, which nothing takes if the task was cancelled before.
    pub fn give(&self, result: T) {
        let _is_over = self.end(Poll::Ready(result));
    }

    /// Ends a step, and wakes the task if it still waits for this work and got the result, or if it was cancelled in
    /// the step and got none.
    fn end(&self, step: Poll<T>) -> Poll<()> {
        let has_result = {
            let mut shared = self.slot.lock();
            match step {
                _ if shared.phase == Phase::Cancelled => return Poll::Ready(()),
                Poll::Ready(result) => {
                    shared.abort = None;
                    shared.result = Some(result);
                    shared.phase = Phase::Waits;
                    true
                }
                Poll::Pending if shared.phase == Phase::RunsLast => {
                    shared.abort = None;
                    shared.phase = Phase::Cancelled;
                    false
                }
                Poll::Pending => {
                    shared.phase = Phase::Waits;
                    return Poll::Pending;
                }
            }
        };
        let woken: Option<Woken> = self.cell.wake_if(|hot| {
            let on = hot.outside.as_ref();
            let is_for_this =
                on.is_some_and(|on| ptr::addr_eq(Arc::as_ptr(on), Arc::as_ptr(&self.slot)));
            let answer = if has_result {
                answer(0)
            } else {
                cancelled(hot.fiber)
            };
            (matches!(hot.state, State::Waiting(_)) && is_for_this)
                .then_some((answer, Results::Numbers))
        });
        cells::schedule(woken.into_iter().collect());
        Poll::Ready(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::task::Poll;
    use std::thread;

    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;

    use super::super::super::cells::{Cell, Counts, NewTask, Origin, Thread};
    use super::super::super::outside::Work;
    use super::super::super::scopes::{Code, Reason, State};
    use super::super::super::{Clock, registry};
    use super::{Deliver, Outside, Slot};

    /// A task that waits for the work of `slot`. No scheduler has it, because its code counts as running.
    fn waiting(slot: &Arc<Slot<u32>>) -> Arc<Cell> {
        let origin = Origin {
            scheduler: registry::next(),
            clock: Clock::Real,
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
        let mut hot = cell.hot();
        hot.thread = Thread::On;
        hot.state = State::Waiting(Reason::Outside(Work::Connection));
        let outside: Arc<dyn Outside> = Arc::<Slot<u32>>::clone(slot);
        hot.outside = Some(outside);
        drop(hot);
        cell
    }

    /// Work of two steps, of which the second one takes something. Says whether it did.
    fn work(deliver: &Deliver<u32>) -> bool {
        let mut took = false;
        if deliver.step(|| Poll::Pending).is_pending() {
            let last = deliver.step(|| {
                took = true;
                Poll::Ready(7)
            });
            assert!(last.is_ready());
        }
        took
    }

    // [EFF-36]
    #[test]
    fn a_cancel_beside_the_last_step_loses_no_result() {
        let rounds = if cfg!(miri) { 4 } else { 2000 };
        for _ in 0..rounds {
            let slot = Slot::new();
            let cell = waiting(&slot);
            let deliver = Deliver::new(&cell, &slot);
            let works = thread::spawn(move || work(&deliver));
            let is_stopped = slot.cancel();
            let took = works.join().unwrap();
            // What a step took came to the task, and a task that was stopped took nothing.
            assert_eq!(slot.take_result(), took.then_some(7));
            assert!(!(is_stopped && took));
            let is_ready = matches!(cell.hot().state, State::Ready);
            assert_eq!(is_ready, !is_stopped);
        }
    }
}
