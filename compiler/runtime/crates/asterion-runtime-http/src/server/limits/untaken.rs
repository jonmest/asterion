//! Answers over HTTP/2 that their client does not take. The connection itself goes on then, with pings for example,
//! because each answer waits for room of its own. HTTP/1.1 has [`super::patience`] for the same.

use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use hyper::body::{Body, Bytes, Frame, SizeHint};
use tokio::time::{self, Instant};

use super::busy::Answer;
use crate::outgoing::Broken;

/// How long a client may take nothing of any answer that waits for it.
pub(crate) const STUCK: Duration = Duration::from_secs(60);

/// How much of an answer goes to HTTP/2 at once, which keeps it until the client takes it.
const PART: usize = 64 * 1024;

/// What the requests on a connection wait for.
pub(crate) struct Untaken(Mutex<State>);

struct State {
    /// How many wait for the client to take a part of their answer.
    for_client: usize,
    /// How many wait for the program: for its answer, or for the next part of it.
    for_program: usize,
    /// When a client took something, or the last request began.
    last: Instant,
}

impl State {
    fn waiting(&mut self, next: Next) -> &mut usize {
        match next {
            Next::Client => &mut self.for_client,
            Next::Program => &mut self.for_program,
        }
    }
}

impl Untaken {
    pub(crate) fn new() -> Arc<Untaken> {
        Arc::new(Untaken(Mutex::new(State {
            for_client: 0,
            for_program: 0,
            last: Instant::now(),
        })))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A request that came.
    pub(crate) fn request(self: &Arc<Untaken>) -> Waits {
        let mut state = self.state();
        state.for_program += 1;
        state.last = Instant::now();
        drop(state);
        Waits {
            untaken: Arc::clone(self),
            next: Next::Program,
        }
    }

    /// Ends when all requests wait for the client, and it took nothing for `limit`.
    pub(crate) async fn is_stuck(&self, limit: Duration) {
        let mut wait = limit;
        loop {
            time::sleep(wait).await;
            let state = self.state();
            let is_waiting = state.for_client > 0 && state.for_program == 0;
            wait = if is_waiting {
                limit.saturating_sub(state.last.elapsed())
            } else {
                limit
            };
            if wait.is_zero() {
                return;
            }
        }
    }
}

/// Who has to do something next for a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Client,
    Program,
}

/// What one request waits for, until its answer was taken.
pub(crate) struct Waits {
    untaken: Arc<Untaken>,
    next: Next,
}

impl Waits {
    /// Notes that the client took a part, and who comes next.
    fn now(&mut self, next: Next) {
        let mut state = self.untaken.state();
        state.last = Instant::now();
        *state.waiting(self.next) -= 1;
        *state.waiting(next) += 1;
        self.next = next;
    }

    /// The body of its answer.
    pub(crate) fn answered(mut self, body: Answer) -> Taken {
        self.now(Next::Client);
        Taken {
            body,
            rest: Bytes::new(),
            waits: self,
        }
    }
}

impl Drop for Waits {
    fn drop(&mut self) {
        *self.untaken.state().waiting(self.next) -= 1;
    }
}

/// The body of an answer over HTTP/2, which hyper asks for the next part only when the client has room for it.
pub(crate) struct Taken {
    body: Answer,
    /// What of the last part was not given yet.
    rest: Bytes,
    waits: Waits,
}

impl Body for Taken {
    type Data = Bytes;
    type Error = Broken;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Broken>>> {
        let this = self.get_mut();
        if this.rest.is_empty() {
            let Poll::Ready(polled) = Pin::new(&mut this.body).poll_frame(context) else {
                this.waits.now(Next::Program);
                return Poll::Pending;
            };
            let data = match polled {
                Some(Ok(frame)) => frame.into_data(),
                Some(Err(broken)) => return Poll::Ready(Some(Err(broken))),
                None => return Poll::Ready(None),
            };
            match data {
                Ok(data) => this.rest = data,
                Err(trailers) => return Poll::Ready(Some(Ok(trailers))),
            }
        }
        this.waits.now(Next::Client);
        let part = this.rest.split_to(this.rest.len().min(PART));
        Poll::Ready(Some(Ok(Frame::data(part))))
    }

    fn is_end_stream(&self) -> bool {
        self.rest.is_empty() && self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        let rest = u64::try_from(self.rest.len()).unwrap_or(u64::MAX);
        let body = self.body.size_hint();
        match body.exact() {
            Some(exact) => SizeHint::with_exact(exact.saturating_add(rest)),
            None => body,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use asterion_runtime_io::reactor;
    use tokio::time;

    use super::{Next, Untaken};

    // [PRG-183]
    #[test]
    fn a_connection_is_stuck_when_all_requests_wait_for_a_client_that_takes_nothing() {
        let limit = Duration::from_millis(100);
        let short = Duration::from_millis(60);
        let untaken = Untaken::new();
        let stuck_within = |time: Duration| {
            let untaken = &untaken;
            async move { time::timeout(time, untaken.is_stuck(limit)).await.is_ok() }
        };
        reactor::tokio().block_on(async {
            assert!(!stuck_within(limit * 3).await);
            let mut first = untaken.request();
            let mut second = untaken.request();
            first.now(Next::Client);
            // The program still works on the second one.
            assert!(!stuck_within(limit * 3).await);
            second.now(Next::Client);
            assert!(!stuck_within(short).await);
            // The client took a part.
            second.now(Next::Client);
            assert!(!stuck_within(short).await);
            assert!(stuck_within(limit * 3).await);
            drop((first, second));
            assert!(!stuck_within(limit * 3).await);
        });
    }
}
