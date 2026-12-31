//! A future that ends with the first of two.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;

use tokio::sync::Notify;

/// Runs `work` until it ends, or until `stop` ends first: then `None`.
pub async fn unless<T>(work: impl Future<Output = T>, stop: impl Future<Output = ()>) -> Option<T> {
    let mut work = pin!(work);
    let mut stop = pin!(stop);
    poll_fn(|context| {
        if let Poll::Ready(value) = work.as_mut().poll(context) {
            return Poll::Ready(Some(value));
        }
        if stop.as_mut().poll(context).is_ready() {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await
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
