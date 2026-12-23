//! Connections of HTTP/2 of a server: at most so many requests at once, and closed when none was
//! open for a while, which hyper does only for HTTP/1.1.

use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use asterion_runtime_io::race;
use hyper::body::{Body, Bytes, Frame, SizeHint};
use hyper::server::conn::http2;
use hyper::service::service_fn;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time;

use super::arrived::{self, Arrival, Peer};
use super::ending::finishing::Finishing;
use super::servers::WAITING_FOR_A_HEAD;
use crate::executor::Reactor;
use crate::io::Io;
use crate::outgoing::{Broken, Outgoing};
use crate::timer;

/// How many requests a client may have open at once on a connection. It waits with more.
const MOST_REQUESTS: u32 = 100;

/// The requests of a connection that are open.
struct Requests {
    open: usize,
    /// When the last one ended, or the connection began.
    since: Instant,
}

/// The requests of a connection, which its tasks share.
type Shared = Arc<Mutex<Requests>>;

/// A request that is open until the body of its answer was sent, or broke off.
struct Busy(Shared);

impl Busy {
    fn new(requests: &Shared) -> Busy {
        let mut found = requests.lock().unwrap_or_else(PoisonError::into_inner);
        found.open += 1;
        drop(found);
        Busy(Arc::clone(requests))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let mut found = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        found.open = found.open.saturating_sub(1);
        found.since = Instant::now();
    }
}

/// The body of an answer, whose request is open until this is dropped.
struct Answer {
    body: Outgoing,
    _busy: Busy,
}

impl Body for Answer {
    type Data = Bytes;
    type Error = Broken;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Broken>>> {
        Pin::new(&mut self.get_mut().body).poll_frame(context)
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

/// Ends when no request was open for `limit`.
async fn unused(requests: &Shared, limit: Duration) {
    let mut wait = limit;
    loop {
        time::sleep(wait).await;
        let found = requests.lock().unwrap_or_else(PoisonError::into_inner);
        let idle = if found.open == 0 {
            found.since.elapsed()
        } else {
            Duration::ZERO
        };
        drop(found);
        wait = limit.saturating_sub(idle);
        if wait.is_zero() {
            return;
        }
    }
}

/// Answers the requests of one connection with HTTP/2, until the client closes it or no request
/// was open for `WAITING_FOR_A_HEAD`, or the server ends. Then the client hears that no more are
/// taken; if it does not close the connection, it is closed after the same time again without one.
pub(super) async fn serve_http2<S>(
    stream: S,
    peer: Arc<Peer>,
    arrival: Arc<Arrival>,
    finishing: Arc<Finishing>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let requests = Arc::new(Mutex::new(Requests {
        open: 0,
        since: Instant::now(),
    }));
    let counted = Arc::clone(&requests);
    let service = service_fn(move |request| {
        let busy = Busy::new(&counted);
        let answer = arrived::arrived(request, Arc::clone(&peer), Arc::clone(&arrival));
        async move {
            let answer = answer.await?;
            Ok::<_, Broken>(answer.map(|body| Answer { body, _busy: busy }))
        }
    });
    let connection = http2::Builder::new(Reactor)
        .timer(timer::Tokio)
        .max_concurrent_streams(MOST_REQUESTS)
        .serve_connection(Io(stream), service);
    let mut connection = pin!(connection);
    let over = race::either(unused(&requests, WAITING_FOR_A_HEAD), finishing.asked());
    let ended = race::unless(connection.as_mut(), over).await;
    if ended.is_some() {
        return;
    }
    connection.as_mut().graceful_shutdown();
    let unanswered = async {
        time::sleep(WAITING_FOR_A_HEAD).await;
        unused(&requests, Duration::from_millis(1)).await;
    };
    drop(race::unless(connection, unanswered).await);
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use asterion_runtime_io::reactor;

    use tokio::time;

    use super::{Busy, Requests, unused};

    // [PRG-18]
    #[test]
    fn a_connection_is_unused_only_when_no_request_was_open_for_the_whole_time() {
        let requests = Arc::new(Mutex::new(Requests {
            open: 0,
            since: Instant::now(),
        }));
        let start = Instant::now();
        let busy = Busy::new(&requests);
        let ended = reactor::tokio().spawn(async move {
            time::sleep(Duration::from_millis(120)).await;
            drop(busy);
        });
        reactor::tokio().block_on(async {
            unused(&requests, Duration::from_millis(50)).await;
            assert!(ended.await.is_ok());
        });
        assert!(start.elapsed() >= Duration::from_millis(170));
    }
}
