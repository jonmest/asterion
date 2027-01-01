//! The end of a connection whose client still sends a body that nobody reads, as after 413. If the server closed it at
//! once, the system would tell the client that the connection broke, and the answer that is on its way would be lost:
//! a proxy says 502 in its place. So the server ends its own side, and takes and drops what still comes for a
//! while (RFC 9112, 9.6).

use std::future::Future;
use std::mem::MaybeUninit;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use hyper::body::Body;
use tokio::io::{AsyncRead, ReadBuf};
use tokio::time::{self, Instant, Sleep};

/// How long the client may send nothing.
const SILENCE: Duration = Duration::from_secs(5);

/// How long all of it may take.
const WHOLE: Duration = Duration::from_secs(30);

/// How much is dropped at once.
const PART: usize = 16 * 1024;

/// Whether the last request of a connection has a body that was not read to its end.
#[derive(Clone, Default)]
pub(crate) struct Unread(Arc<AtomicBool>);

impl Unread {
    /// A request with this body came.
    pub(crate) fn came<B: Body>(&self, body: &B) {
        self.0.store(!body.is_end_stream(), Ordering::SeqCst);
    }

    /// Its body was read to its end.
    pub(crate) fn is_read(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    pub(crate) fn is_left(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// What still comes on a connection whose own side has ended.
pub(crate) struct Rest {
    last: Instant,
    /// Ends when the client sent nothing for too long, or when all of it took too long.
    over: Pin<Box<Sleep>>,
    until: Instant,
}

impl Rest {
    pub(crate) fn new() -> Rest {
        let now = Instant::now();
        Rest {
            last: now,
            over: Box::pin(time::sleep(SILENCE)),
            until: now + WHOLE,
        }
    }

    /// Drops what comes from `stream`. It is ready when the client ended its side or broke the connection, or when it
    /// took too long.
    pub(crate) fn poll_end<S: AsyncRead + Unpin>(
        &mut self,
        stream: &mut S,
        context: &mut Context<'_>,
    ) -> Poll<()> {
        let mut part = [MaybeUninit::<u8>::uninit(); PART];
        loop {
            let mut buffer = ReadBuf::uninit(&mut part);
            match Pin::new(&mut *stream).poll_read(context, &mut buffer) {
                Poll::Ready(Ok(())) if !buffer.filled().is_empty() => self.last = Instant::now(),
                Poll::Ready(_) => return Poll::Ready(()),
                Poll::Pending => break,
            }
            if Instant::now() >= self.until {
                return Poll::Ready(());
            }
        }
        loop {
            ready!(self.over.as_mut().poll(context));
            let end = (self.last + SILENCE).min(self.until);
            if Instant::now() >= end {
                return Poll::Ready(());
            }
            self.over.as_mut().reset(end);
        }
    }
}
