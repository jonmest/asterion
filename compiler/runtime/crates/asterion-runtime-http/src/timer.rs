//! The clock of Tokio for hyper, which needs one for the time limits of a connection.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use hyper::rt::{Sleep, Timer};
use tokio::time;

/// The timers of Tokio.
#[derive(Debug, Clone, Copy)]
pub(super) struct Tokio;

/// A sleep of Tokio, which hyper wants to be `Unpin`.
struct Asleep(Pin<Box<time::Sleep>>);

impl Future for Asleep {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        self.0.as_mut().poll(context)
    }
}

impl Sleep for Asleep {}

impl Timer for Tokio {
    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Sleep>> {
        Box::pin(Asleep(Box::pin(time::sleep(duration))))
    }

    fn sleep_until(&self, deadline: Instant) -> Pin<Box<dyn Sleep>> {
        let deadline = time::Instant::from_std(deadline);
        Box::pin(Asleep(Box::pin(time::sleep_until(deadline))))
    }

    /// Moves the deadline of a sleep of Tokio, which hyper does for the time limit of the head of
    /// each request of a connection, without a new sleep.
    fn reset(&self, sleep: &mut Pin<Box<dyn Sleep>>, deadline: Instant) {
        match sleep.as_mut().downcast_mut_pin::<Asleep>() {
            Some(asleep) => {
                let deadline = time::Instant::from_std(deadline);
                asleep.get_mut().0.as_mut().reset(deadline);
            }
            None => *sleep = self.sleep_until(deadline),
        }
    }
}
