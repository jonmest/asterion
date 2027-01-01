//! Connections of HTTP/2 of a server: at most so many requests at once, and closed when none was
//! open for a while, which hyper does only for HTTP/1.1.

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_io::places::Seat;
use asterion_runtime_io::race;
use hyper::server::conn::http2;
use hyper::service::service_fn;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time;

use super::super::arrived::{self, Arrival, Peer};
use super::super::servers::{self, Around};
use super::busy;
use super::patience::Patient;
use super::unread::Unread;
use super::untaken::{STUCK, Untaken};
use crate::executor::Reactor;
use crate::io::Io;
use crate::outgoing::Broken;
use crate::timer;

/// How long a client may take to close a connection after it heard that no more requests are taken.
const CLOSING: Duration = Duration::from_secs(5);

/// How many requests a client may have open at once on a connection. It waits with more.
const MOST_REQUESTS: u32 = 100;

/// How much of the body of a request may come before the program reads it.
const AHEAD: u32 = 256 * 1024;

/// The same for all requests of a connection together. With less, some whose bodies the program does not read yet would
/// keep those of all others from coming, and behind a proxy the others are those of other people.
const AHEAD_TOGETHER: u32 = MOST_REQUESTS * AHEAD;

/// Ends when no request was open for `limit`.
async fn unused(seat: &Seat, limit: Duration) {
    let mut wait = limit;
    loop {
        time::sleep(wait).await;
        wait = limit.saturating_sub(seat.idle());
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
    around: Around,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Around { seat, finishing } = around;
    let idle = finishing.idle();
    let of_service = Arc::clone(&seat);
    let untaken = Untaken::new();
    let of_answers = Arc::clone(&untaken);
    let service = service_fn(move |request| {
        let answer = arrived::arrived(request, Arc::clone(&peer), &arrival);
        let answer = busy::counted(&of_service, answer);
        let waits = of_answers.request();
        async move { Ok::<_, Broken>(answer.await?.map(|body| waits.answered(body))) }
    });
    let connection = http2::Builder::new(Reactor)
        .timer(timer::Tokio)
        .max_concurrent_streams(MOST_REQUESTS)
        .max_header_list_size(servers::MOST_OF_HEAD_HTTP2)
        .initial_stream_window_size(AHEAD)
        .initial_connection_window_size(AHEAD_TOGETHER)
        .serve_connection(Io(Patient::new(stream, None, Unread::default())), service);
    // In a place of its own, as that of HTTP/1.1.
    let mut connection = Box::pin(connection);
    let asked = finishing
        .end()
        .asked_on(|| seat.is_unused().then(|| seat.idle()));
    let over = race::either(unused(&seat, idle), race::either(asked, seat.leaves()));
    let ended = race::unless(
        race::unless(connection.as_mut(), untaken.is_stuck(STUCK)),
        over,
    )
    .await;
    // Whoever took nothing for too long does not hear why.
    if ended.is_some() {
        return;
    }
    connection.as_mut().graceful_shutdown();
    let unanswered = async {
        time::sleep(CLOSING).await;
        unused(&seat, Duration::from_millis(1)).await;
    };
    let unanswered = race::either(unanswered, untaken.is_stuck(STUCK));
    drop(race::unless(connection, unanswered).await);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use asterion_runtime_io::places::Seat;
    use asterion_runtime_io::reactor;

    use tokio::time;

    use super::unused;

    // [PRG-18]
    #[test]
    fn a_connection_is_unused_only_when_no_request_was_open_for_the_whole_time() {
        let seat = Seat::alone();
        let start = Instant::now();
        let busy = seat.another();
        let of_test = Arc::clone(&seat);
        let ended = reactor::begin_for(async move {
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
