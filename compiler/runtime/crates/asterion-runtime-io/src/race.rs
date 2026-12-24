//! A future that ends with the first of two.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

use tokio::sync::watch;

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

/// Ends the work of others: a connection that is closed, or a listener that is stopped.
pub struct Stopper(watch::Sender<bool>);

impl Default for Stopper {
    fn default() -> Stopper {
        Stopper::new()
    }
}

impl Stopper {
    /// A stopper that has not stopped yet.
    #[must_use]
    pub fn new() -> Stopper {
        Stopper(watch::Sender::new(false))
    }

    /// Ends what waits for `stopped`, now and later.
    pub fn stop(&self) {
        self.0.send_replace(true);
    }

    /// Whether `stop` was called.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        *self.0.borrow()
    }

    /// Ends when `stop` was called.
    pub fn stopped(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut receiver = self.0.subscribe();
        async move {
            receiver.wait_for(|stopped| *stopped).await.ok();
        }
    }
}
