//! What the requests on one connection of HTTP/2 have together. A connection takes as many at once as its server
//! allows, so that one more goes on another connection and does not wait for the end of answers that may have none, such
//! as events. And a connection on which nothing comes any more takes no new request: a firewall forgot it, or the
//! machine at the other end is gone, and the system would notice that only after a quarter of an hour. gRPC has its own
//! connections, and the same rules for them.

use std::future::Future;
use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use asterion_runtime_io::machine::clock::Moment;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;

/// How long nothing came while a request waited, until its end without an answer means that the connection is dead. So
/// a program that often gives up a request after a moment, as a search while somebody types, keeps its connection.
const SILENCE: Duration = Duration::from_secs(1);

/// The requests on a connection.
#[derive(Default)]
pub struct Together {
    state: Mutex<State>,
    /// Whether something came.
    has_begun: watch::Sender<bool>,
}

#[derive(Default)]
struct State {
    /// How many requests are open: until their answer was read or left.
    open: usize,
    /// How many of them wait for the head of their answer.
    waiting: usize,
    /// Since when requests wait and nothing came. A request that was given up leaves it as it is.
    asked: Option<Moment>,
    /// When something came the last time.
    heard: Option<Moment>,
    is_silent: bool,
}

impl Together {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A place for one more request, if fewer than `most` are open and the connection is not silent.
    #[must_use]
    pub fn place(self: &Arc<Together>, most: usize) -> Option<Ride> {
        let mut state = self.state();
        if state.is_silent || state.open >= most {
            return None;
        }
        state.open += 1;
        state.waiting += 1;
        state.asked.get_or_insert_with(Moment::now);
        drop(state);
        Some(Ride {
            together: Arc::clone(self),
            waits: AtomicBool::new(true),
        })
    }

    /// Whether a request is open.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.state().open > 0
    }

    /// Whether one more request can have a place.
    #[must_use]
    pub fn has_room(&self, most: usize) -> bool {
        let state = self.state();
        !state.is_silent && state.open < most
    }

    /// Whether nothing came for so long that the connection counts as dead.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.state().is_silent
    }

    /// Ends when something came for the first time. A server that listens and does not answer has no connection yet.
    pub fn begins(&self) -> impl Future<Output = ()> + Send + use<> {
        let mut has_begun = self.has_begun.subscribe();
        async move {
            has_begun.wait_for(|has_begun| *has_begun).await.ok();
        }
    }

    /// Something came, whatever it is. A server that only answers or sends pings is there, and its answer is slow: the time
    /// of the request ends the wait then, and the connection stays for others.
    fn heard(&self) {
        let now = Moment::now();
        let mut state = self.state();
        if state.heard.is_none() {
            self.has_begun.send_replace(true);
        }
        state.heard = Some(now);
        state.asked = (state.waiting > 0).then_some(now);
    }
}

/// Whether `since` is so long ago that something should have come.
fn is_long(since: Option<Moment>) -> bool {
    since.is_some_and(|since| since.elapsed() >= SILENCE)
}

/// The place of one request on a connection, until its answer was read or left.
pub struct Ride {
    together: Arc<Together>,
    waits: AtomicBool,
}

impl Ride {
    /// The head of the answer came, or the server or the connection ended the request.
    pub fn is_answered(&self) {
        if self.waits.swap(false, Ordering::AcqRel) {
            self.together.state().waiting -= 1;
        }
    }

    /// The next part of the answer did not come in time.
    pub fn is_late(&self) {
        let mut state = self.together.state();
        state.is_silent |= is_long(state.heard);
    }
}

impl Drop for Ride {
    fn drop(&mut self) {
        let mut state = self.together.state();
        state.open -= 1;
        if *self.waits.get_mut() {
            state.waiting -= 1;
            state.is_silent |= is_long(state.asked);
        }
    }
}

/// A connection that says when something came.
pub struct Heard<S> {
    stream: S,
    together: Arc<Together>,
}

impl<S> Heard<S> {
    /// The connection `stream`, whose requests are in `together`.
    pub fn new(stream: S, together: &Arc<Together>) -> Heard<S> {
        Heard {
            stream,
            together: Arc::clone(together),
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Heard<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let before = buffer.filled().len();
        let polled = Pin::new(&mut this.stream).poll_read(context, buffer);
        if buffer.filled().len() > before {
            this.together.heard();
        }
        polled
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Heard<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(context, bytes)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write_vectored(context, parts)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(context)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use super::Together;

    // [PRG-186]
    #[test]
    fn a_connection_takes_as_many_requests_as_the_server_allows() {
        let together = Arc::new(Together::default());
        let first = together.place(2);
        let second = together.place(2).unwrap();
        assert!(together.place(2).is_none());
        second.is_answered();
        // Its answer is still read.
        assert!(!together.has_room(2));
        drop(second);
        assert!(together.has_room(2));
        assert!(first.is_some());
        assert!(!together.is_silent());
    }

    // [PRG-186]
    #[test]
    fn a_connection_is_silent_when_requests_were_given_up_and_nothing_came() {
        let together = Arc::new(Together::default());
        drop(together.place(9));
        assert!(!together.is_silent());
        thread::sleep(Duration::from_millis(600));
        drop(together.place(9));
        assert!(!together.is_silent());
        let waiting = together.place(9);
        thread::sleep(Duration::from_millis(600));
        together.heard();
        drop(waiting);
        assert!(!together.is_silent());
        let waiting = together.place(9);
        thread::sleep(Duration::from_millis(600));
        drop(waiting);
        thread::sleep(Duration::from_millis(600));
        drop(together.place(9));
        assert!(together.is_silent());
        assert!(together.place(9).is_none());
    }
}
