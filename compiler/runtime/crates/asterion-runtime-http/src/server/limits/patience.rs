//! A connection of a server whose client may not be too slow. Whoever sends a head byte by byte, or takes no bytes of an
//! answer, would otherwise hold a connection for as long as it likes.

use std::io::{self, ErrorKind, IoSlice};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use asterion_runtime_io::places::Seat;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{self, Instant, Sleep};

use super::unread::{Rest, Unread};

/// How long the head of a request may take from its first byte on.
const HEAD: Duration = Duration::from_secs(10);

/// How long a client may take nothing of what waits for it.
const STUCK: Duration = Duration::from_secs(60);

/// How long the next bytes of an answer may take after the client ended its side of the connection. One that sends
/// nothing more can still wait for the answer, as `nc -N` and some checks of load balancers do. One that went away looks
/// the same until something is written to it, and nobody should work for it any more.
const HALF_CLOSED: Duration = Duration::from_millis(100);

/// The head of a request that began. Nearly all come whole at once, so its timer is set only when more of it has to
/// be waited for: a timer that is due before all others wakes the thread that waits for them.
struct Head {
    began: Instant,
    limit: Option<Pin<Box<Sleep>>>,
}

/// A connection with limits of time.
pub(crate) struct Patient<S> {
    stream: S,
    /// What a connection of HTTP/1.1 notes of its requests. HTTP/2 has heads between bodies, and its idle connections are closed.
    seat: Option<Arc<Seat>>,
    /// The head that began and is not whole yet.
    head: Option<Head>,
    /// Ends when the client has to take something.
    stuck: Option<Pin<Box<Sleep>>>,
    /// Ends when a client that sends nothing more counts as one that went away.
    half_closed: Option<Pin<Box<Sleep>>>,
    /// Whether the client may still send a body that nobody reads.
    unread: Unread,
    /// What still comes after the last answer.
    rest: Option<Rest>,
}

impl<S> Patient<S> {
    pub(crate) fn new(stream: S, seat: Option<Arc<Seat>>, unread: Unread) -> Patient<S> {
        Patient {
            stream,
            seat,
            head: None,
            stuck: None,
            half_closed: None,
            unread,
            rest: None,
        }
    }

    /// Whether the end of what the client sends has to wait, because an answer is not whole. hyper ends the connection
    /// as soon as it knows of the end, and drops what it did not write yet. It is the same while the program has not
    /// read the body: all of it can be here. If it is not, the program hears of that a moment later.
    fn holds_the_end(&mut self, context: &mut Context<'_>) -> bool {
        let Some(seat) = &self.seat else {
            return false;
        };
        let is_writing = self.stuck.is_some();
        if !is_writing && !seat.is_busy() {
            return false;
        }
        let half_closed = self
            .half_closed
            .get_or_insert_with(|| Box::pin(time::sleep(HALF_CLOSED)));
        if half_closed.as_mut().poll(context).is_pending() {
            return true;
        }
        if is_writing {
            // Whoever reads asks again later, also if somebody else writes, as on a web socket.
            half_closed.as_mut().reset(Instant::now() + HALF_CLOSED);
            return half_closed.as_mut().poll(context).is_pending();
        }
        false
    }

    /// Something is written, so the time for the next bytes begins again.
    fn writes(&mut self) {
        if let Some(half_closed) = &mut self.half_closed {
            half_closed.as_mut().reset(Instant::now() + HALF_CLOSED);
        }
    }

    /// Notes whether writing went on, and fails when it did not for too long.
    fn after_writing<T>(
        &mut self,
        context: &mut Context<'_>,
        polled: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if polled.is_ready() {
            self.stuck = None;
            return polled;
        }
        let stuck = self
            .stuck
            .get_or_insert_with(|| Box::pin(time::sleep(STUCK)));
        ready!(stuck.as_mut().poll(context));
        Poll::Ready(Err(ErrorKind::TimedOut.into()))
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Patient<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let before = buffer.filled().len();
        let polled = Pin::new(&mut this.stream).poll_read(context, buffer);
        let is_end = matches!(polled, Poll::Ready(Ok(()))) && buffer.filled().len() == before;
        if is_end && buffer.remaining() > 0 && this.holds_the_end(context) {
            return Poll::Pending;
        }
        let seat = this.seat.as_ref().filter(|seat| !seat.is_busy());
        let Some(seat) = seat else {
            this.head = None;
            return polled;
        };
        if polled.is_ready() && buffer.filled().len() > before && this.head.is_none() {
            seat.begins();
            this.head = Some(Head {
                began: Instant::now(),
                limit: None,
            });
        }
        if polled.is_pending()
            && let Some(Head { began, limit }) = &mut this.head
        {
            let limit = limit.get_or_insert_with(|| Box::pin(time::sleep_until(*began + HEAD)));
            ready!(limit.as_mut().poll(context));
            return Poll::Ready(Err(ErrorKind::TimedOut.into()));
        }
        polled
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for Patient<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.writes();
        let polled = Pin::new(&mut this.stream).poll_write(context, bytes);
        this.after_writing(context, polled)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.writes();
        let polled = Pin::new(&mut this.stream).poll_write_vectored(context, parts);
        this.after_writing(context, polled)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let polled = Pin::new(&mut this.stream).poll_flush(context);
        this.after_writing(context, polled)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.rest.is_none() {
            let polled = Pin::new(&mut this.stream).poll_shutdown(context);
            ready!(this.after_writing(context, polled))?;
        }
        // Of HTTP/1.1 only: a client of HTTP/2 hears about each request that it can stop sending.
        let is_left = this.unread.is_left() || this.head.is_some();
        if this.seat.is_none() || !is_left {
            return Poll::Ready(Ok(()));
        }
        let rest = this.rest.get_or_insert_with(Rest::new);
        rest.poll_end(&mut this.stream, context).map(Ok)
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_io::places::Seat;
    use asterion_runtime_io::reactor;
    use tokio::io::{self, AsyncReadExt, AsyncWriteExt};
    use tokio::time;

    use super::{Head, Patient};

    // [PRG-183]
    #[test]
    fn only_a_head_that_has_to_be_waited_for_has_a_timer() {
        let has_timer = |head: &Option<Head>| head.as_ref().map(|head| head.limit.is_some());
        let (mut client, server) = io::duplex(1024);
        let mut server = Patient::new(server, Some(Seat::alone()), super::Unread::default());
        reactor::tokio().block_on(async {
            client.write_all(b"GET /").await.unwrap();
            assert_eq!(server.read(&mut [0; 64]).await.unwrap(), 5);
            assert_eq!(has_timer(&server.head), Some(false));
            let moment = time::Duration::from_millis(10);
            let more = time::timeout(moment, server.read(&mut [0; 64])).await;
            assert!(more.is_err());
            assert_eq!(has_timer(&server.head), Some(true));
        });
    }
}
