//! Connections of HTTP/2 of a server: at most so many requests at once, and closed when none was
//! open for a while, which hyper does only for HTTP/1.1.

use std::pin::pin;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_io::race;
use hyper::server::conn::http2;
use hyper::service::service_fn;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time;

use super::super::arrived::{self, Arrival, Peer};
use super::super::ending::finishing::Finishing;
use super::super::servers;
use super::busy::{self, Requests, Shared};
use super::patience::Patient;
use crate::executor::Reactor;
use crate::io::Io;
use crate::timer;

/// How long a client may take to close a connection after it heard that no more requests are taken.
const CLOSING: Duration = Duration::from_secs(5);

/// How many requests a client may have open at once on a connection. It waits with more.
const MOST_REQUESTS: u32 = 100;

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
/// was open for the time of the settings, or the server ends. Then the client hears that no more are
/// taken; if it does not close the connection, it is closed after the same time again without one.
pub(crate) async fn serve_http2<S>(
    stream: S,
    peer: Arc<Peer>,
    arrival: Arc<Arrival>,
    finishing: Arc<Finishing>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let idle = finishing.idle();
    let requests = Requests::none();
    let of_service = Arc::clone(&requests);
    let service = service_fn(move |request| {
        let answer = arrived::arrived(request, Arc::clone(&peer), Arc::clone(&arrival));
        busy::counted(&of_service, answer)
    });
    let connection = http2::Builder::new(Reactor)
        .timer(timer::Tokio)
        .max_concurrent_streams(MOST_REQUESTS)
        .max_header_list_size(servers::MOST_OF_HEAD_HTTP2)
        .serve_connection(Io(Patient::new(stream, None)), service);
    let mut connection = pin!(connection);
    let asked = finishing.asked_on(Instant::now(), || Requests::is_unused(&requests));
    let over = race::either(unused(&requests, idle), asked);
    let ended = race::unless(connection.as_mut(), over).await;
    if ended.is_some() {
        return;
    }
    connection.as_mut().graceful_shutdown();
    let unanswered = async {
        time::sleep(CLOSING).await;
        unused(&requests, Duration::from_millis(1)).await;
    };
    drop(race::unless(connection, unanswered).await);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use asterion_runtime_io::reactor;

    use tokio::time;

    use super::unused;
    use crate::server::limits::busy::{Busy, Requests};

    // [PRG-18]
    #[test]
    fn a_connection_is_unused_only_when_no_request_was_open_for_the_whole_time() {
        let requests = Requests::none();
        let start = Instant::now();
        let busy = Busy::new(&requests);
        let of_test = Arc::clone(&requests);
        let ended = reactor::tokio().spawn(async move {
            time::sleep(Duration::from_millis(120)).await;
            drop(busy);
        });
        reactor::tokio().block_on(async {
            unused(&of_test, Duration::from_millis(50)).await;
            assert!(ended.await.is_ok());
        });
        assert!(start.elapsed() >= Duration::from_millis(170));
    }
}
