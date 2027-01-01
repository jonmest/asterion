//! How the result of work outside of the program comes to the task that waits for it, step by step.
//!
//! A step of the work can take something that comes only once, such as bytes of a connection. So a cancel that comes
//! while a step runs waits for its end: if the step gave the result, the task goes on with it and stops at its next
//! operation of `Async`, and otherwise it stops then. A cancel between two steps stops the task at once.

use std::ptr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use asterion_runtime_fibers::fibers::Results;

use super::super::answer;
use super::super::cells::{self, Cell, Woken};
use super::super::running::cancelled;
use super::super::scopes::State;
use super::outside::Abort;

/// The states of a slot for one wait. The work waits for something itself:
const WAITS: u8 = 0;
/// A step of it runs.
const RUNS: u8 = 1;
/// A step of it runs, and the task was cancelled meanwhile.
const RUNS_LAST: u8 = 2;
/// The task was cancelled, so nothing takes a result.
const CANCELLED: u8 = 3;
/// The result of the work is there for the task to take.
const DONE: u8 = 4;

/// How a pending step ended.
enum Finish {
    /// It waits for more.
    Waits,
    /// The task was cancelled in it, and is woken to stop (not with a result).
    Woken,
    /// Nothing more to do.
    Over,
}

/// Work outside of the program that a task waits for, whatever it gives.
pub(crate) trait Outside: Send + Sync {
    /// Takes a task that is cancelled away from the work, and stops the work. Gives back `false` if the result came
    /// already, or if a step runs that can still give it: then the task goes on with it, or stops after the step.
    fn cancel(&self) -> bool;
}

/// What the work and the task that waits for it share.
pub(crate) struct Slot<T> {
    phase: AtomicU8,
    inner: Mutex<Inner<T>>,
}

struct Inner<T> {
    result: Option<T>,
    /// Stops the work, once `start` gave it and until the result came.
    abort: Option<Abort>,
}

impl<T> Slot<T> {
    pub(crate) fn new() -> Arc<Slot<T>> {
        Arc::new(Slot {
            phase: AtomicU8::new(WAITS),
            inner: Mutex::new(Inner {
                result: None,
                abort: None,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner<T>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn take_result(&self) -> Option<T> {
        self.lock().result.take()
    }

    /// Whether the work gave its result or stopped, so the task may already be ready.
    pub(super) fn may_have_woken(&self) -> bool {
        matches!(self.phase.load(Ordering::Acquire), DONE | CANCELLED)
    }

    /// Notes that a step runs, unless the work is over or the task was cancelled.
    pub(super) fn begin_step(&self) -> bool {
        let mut phase = self.phase.load(Ordering::Acquire);
        loop {
            if phase != WAITS {
                return false;
            }
            match self
                .phase
                .compare_exchange(WAITS, RUNS, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return true,
                Err(now) => phase = now,
            }
        }
    }

    /// Keeps what stops the work, unless the result came or the task was cancelled meanwhile: then it
    /// is not needed, or the work stops now.
    pub(super) fn keep_abort(&self, abort: Abort) {
        let mut abort = Some(abort);
        let stop_now = {
            let mut inner = self.lock();
            match self.phase.load(Ordering::Acquire) {
                CANCELLED => true,
                DONE => false,
                _ => {
                    inner.abort = abort.take();
                    false
                }
            }
        };
        if stop_now && let Some(abort) = abort {
            abort();
        }
    }

    /// Publishes the result, unless the task was cancelled first. Gives back whether to wake it
    /// with the result.
    fn finish_with_result(&self, result: T) -> bool {
        let mut phase = self.phase.load(Ordering::Acquire);
        loop {
            match phase {
                CANCELLED | DONE => return false,
                _ => match self.phase.compare_exchange(
                    phase,
                    DONE,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => break,
                    Err(now) => phase = now,
                },
            }
        }
        let abort = {
            let mut inner = self.lock();
            inner.result = Some(result);
            inner.abort.take()
        };
        drop(abort);
        true
    }

    /// Notes that the step waits for more, unless the task was cancelled in it: gives back whether
    /// to wake the task to stop.
    fn finish_pending(&self) -> Finish {
        let mut phase = self.phase.load(Ordering::Acquire);
        loop {
            match phase {
                RUNS => match self.phase.compare_exchange(
                    RUNS,
                    WAITS,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => return Finish::Waits,
                    Err(now) => phase = now,
                },
                RUNS_LAST => match self.phase.compare_exchange(
                    RUNS_LAST,
                    CANCELLED,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => {
                        let abort = {
                            let mut inner = self.lock();
                            inner.abort.take()
                        };
                        drop(abort);
                        return Finish::Woken;
                    }
                    Err(now) => phase = now,
                },
                _ => return Finish::Over,
            }
        }
    }
}

impl<T: Send> Outside for Slot<T> {
    fn cancel(&self) -> bool {
        let mut phase = self.phase.load(Ordering::Acquire);
        loop {
            match phase {
                WAITS => match self.phase.compare_exchange(
                    WAITS,
                    CANCELLED,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => {
                        let abort = {
                            let mut inner = self.lock();
                            inner.abort.take()
                        };
                        if let Some(abort) = abort {
                            abort();
                        }
                        return true;
                    }
                    Err(now) => phase = now,
                },
                CANCELLED => return true,
                RUNS => match self.phase.compare_exchange(
                    RUNS,
                    RUNS_LAST,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => return false,
                    Err(now) => phase = now,
                },
                _ => return false,
            }
        }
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
        if !self.slot.begin_step() {
            return Poll::Ready(());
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
        let has_result = match step {
            Poll::Ready(result) => {
                if !self.slot.finish_with_result(result) {
                    return Poll::Ready(());
                }
                true
            }
            Poll::Pending => match self.slot.finish_pending() {
                Finish::Waits => return Poll::Pending,
                Finish::Over => return Poll::Ready(()),
                Finish::Woken => false,
            },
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
        cells::schedule(woken);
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
    use super::super::super::outside::{Abort, Work};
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
    fn a_stop_of_the_work_runs_without_the_slot_locked() {
        let slot = Slot::<u32>::new();
        let inside = Arc::clone(&slot);
        let abort: Abort = Box::new(move || {
            let _ = inside.take_result();
        });
        slot.keep_abort(abort);
        assert!(slot.cancel());

        let late = Slot::<u32>::new();
        assert!(late.cancel());
        let inside = Arc::clone(&late);
        late.keep_abort(Box::new(move || {
            let _ = inside.take_result();
        }));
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
