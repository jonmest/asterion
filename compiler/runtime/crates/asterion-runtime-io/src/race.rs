//! A future that ends with the first of two.

/// The task that answers a request or a call, and whether the other side has left. Cancelling the
/// task directly, without a task of its own that watches, follows what HTTP's `Gone` does.
#[derive(Debug, Default)]
pub struct Cancel {
    /// The task whose code answers now, or 0.
    task: AtomicU64,
    /// The answer ended, or the other side left already.
    over: AtomicBool,
    /// The other side left before the answer was done.
    has_left: AtomicBool,
}

impl Cancel {
    /// A new slot, with no task and no end yet.
    #[must_use]
    pub fn new() -> Cancel {
        Cancel::default()
    }

    /// The answer is whole: nothing is cancelled anymore.
    pub fn sent(&self) {
        self.over.store(true, Ordering::SeqCst);
    }

    /// The other side left: cancels the task that answers, if one runs.
    pub fn left(&self) {
        if self.over.swap(true, Ordering::SeqCst) {
            return;
        }
        self.has_left.store(true, Ordering::SeqCst);
        self.stop();
    }

    /// Whether the other side left before the answer was whole.
    #[must_use]
    pub fn has_left(&self) -> bool {
        self.has_left.load(Ordering::SeqCst)
    }

    /// Whether a task answers now.
    #[must_use]
    pub fn has_task(&self) -> bool {
        self.task.load(Ordering::SeqCst) != 0
    }

    /// Cancels the task that answers, if one runs.
    pub fn stop(&self) {
        let task = self.task.load(Ordering::SeqCst);
        if task != 0 {
            tasks::cancel_task(task);
        }
    }

    /// Notes the task whose code answers, or 0 when it ended. A side that left before found no task
    /// to cancel, so the task is cancelled here: `left` and this each write before they read, so at
    /// least one of them sees the other.
    pub fn answered_by(&self, task: u64) {
        self.task.store(task, Ordering::SeqCst);
        if task != 0 && self.has_left.load(Ordering::SeqCst) {
            tasks::cancel_task(task);
        }
    }
}

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Context, Poll};

use asterion_runtime_tasks as tasks;
use tokio::sync::Notify;

/// Runs `work` until it ends, or until `stop` ends first: then `None`. An `async` function here would hold both futures
/// twice, as it got them and as it waits for them, and those of a connection have thousands of bytes.
pub fn unless<Work: Future, Stop: Future<Output = ()>>(
    work: Work,
    stop: Stop,
) -> Unless<Work, Stop> {
    Unless { work, stop }
}

/// What [`unless`] gives.
#[must_use]
pub struct Unless<Work, Stop> {
    work: Work,
    stop: Stop,
}

impl<Work: Future, Stop: Future<Output = ()>> Future for Unless<Work, Stop> {
    type Output = Option<Work::Output>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        // SAFETY: nothing here moves one of the futures, and `Unless` has no `Drop` that could.
        let this = unsafe { self.get_unchecked_mut() };
        // SAFETY: `work` is pinned as long as `self` is, which is only `Unpin` if both futures are.
        let work = unsafe { Pin::new_unchecked(&mut this.work) };
        // SAFETY: as for `work`.
        let stop = unsafe { Pin::new_unchecked(&mut this.stop) };
        if let Poll::Ready(value) = work.poll(context) {
            return Poll::Ready(Some(value));
        }
        stop.poll(context).map(|()| None)
    }
}

/// Ends with the first of two.
pub async fn either(first: impl Future<Output = ()>, second: impl Future<Output = ()>) {
    unless(first, second).await;
}

/// Ends the work of others: a connection that is closed, or a listener that is stopped. Dropping it does so as well.
/// Whoever does something with a connection has to hear of its end, but hardly anybody ever does. So `stopped` costs
/// next to nothing until it has to wait.
pub struct Stopper(Arc<End>);

struct End {
    is_there: AtomicBool,
    comes: Notify,
}

impl Default for Stopper {
    fn default() -> Stopper {
        Stopper::new()
    }
}

impl Stopper {
    /// A stopper that has not stopped yet.
    #[must_use]
    pub fn new() -> Stopper {
        Stopper(Arc::new(End {
            is_there: AtomicBool::new(false),
            comes: Notify::new(),
        }))
    }

    /// Ends what waits for `stopped`, now and later.
    pub fn stop(&self) {
        self.0.is_there.store(true, Ordering::SeqCst);
        self.0.comes.notify_waiters();
    }

    /// Whether `stop` was called.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.0.is_there.load(Ordering::SeqCst)
    }

    /// Ends when `stop` was called.
    pub fn stopped(&self) -> impl Future<Output = ()> + Send + use<> {
        let end = Arc::clone(&self.0);
        async move {
            // It hears of a `stop` from here on, so none is missed between the look and the wait.
            let comes = end.comes.notified();
            if !end.is_there.load(Ordering::SeqCst) {
                comes.await;
            }
        }
    }
}

impl Drop for Stopper {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::future;
    use std::thread;

    use super::{Stopper, unless};
    use crate::reactor;

    // [PRG-17]
    #[test]
    fn a_race_holds_what_runs_in_it_once() {
        let large = [7_u8; 4000];
        let work = async move {
            future::ready(()).await;
            large.iter().map(|byte| u32::from(*byte)).sum::<u32>()
        };
        let alone = size_of_val(&work);
        let race = unless(unless(work, future::pending()), future::pending());
        assert!(size_of_val(&race) <= alone + 32);
        assert_eq!(reactor::block_on(race), Some(Some(28_000)));
    }

    // [PRG-17]
    #[test]
    fn whoever_waits_hears_of_the_end_whenever_it_comes() {
        for _ in 0..500 {
            let stopper = Stopper::new();
            let (early, other) = (stopper.stopped(), stopper.stopped());
            let stops = thread::spawn(move || {
                stopper.stop();
                stopper
            });
            let ended = reactor::block_on(unless(future::pending::<()>(), early));
            assert!(ended.is_none());
            let stopper = stops.join().unwrap();
            assert!(stopper.is_stopped());
            reactor::block_on(async {
                other.await;
                stopper.stopped().await;
            });
        }
    }

    // [PRG-17]
    #[test]
    fn a_cancel_slot_remembers_a_side_that_left_first() {
        let leave = super::Cancel::new();
        assert!(!leave.has_task());
        assert!(!leave.has_left());
        leave.answered_by(0);
        leave.left();
        assert!(leave.has_left());
        let ended = super::Cancel::new();
        ended.left();
        ended.sent();
        assert!(ended.has_left());
        let done = super::Cancel::new();
        done.sent();
        done.left();
        assert!(!done.has_left());
    }

    // [PRG-17]
    #[test]
    fn work_that_is_done_comes_before_the_end_and_a_dropped_stopper_is_one() {
        let stopper = Stopper::new();
        let end = stopper.stopped();
        assert!(!stopper.is_stopped());
        drop(stopper);
        reactor::block_on(async {
            assert_eq!(unless(async { 7 }, end).await, Some(7));
            let end = Stopper::new().stopped();
            assert_eq!(unless(future::pending::<()>(), end).await, None);
        });
    }
}
