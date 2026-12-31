//! The bodies that a server or the client sends: whole, or in parts that the program writes.

use std::error::Error;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use hyper::body::{Body, Bytes, Frame, SizeHint};
use tokio::sync::mpsc;
use tokio::time::{self, Sleep};

use crate::server::ending::gone::Watch;

/// A body that is sent.
pub(super) enum Outgoing {
    /// All of it, or nothing more.
    Whole(Option<Bytes>),
    /// The parts that a writer sends, until it ends. A writer that stopped first broke it off.
    /// An answer of a server watches whether its client goes away until the body ended.
    Parts {
        parts: mpsc::Receiver<Bytes>,
        broken: Arc<AtomicBool>,
        /// How many bytes have to come still, if the head of the answer says how many there are.
        left: Option<u64>,
        /// Ends when what was written before it broke has gone out.
        breaks: Option<Pin<Box<Sleep>>>,
        watch: Option<Watch>,
    },
}

/// How long a body that was broken off waits until the connection ends. hyper drops what it did not send yet, also the
/// status and the headers. A proxy that gets nothing at all takes the connection for one that was closed before the
/// request came, and lets its client send the request again.
const GOES_OUT: Duration = Duration::from_millis(10);

impl Outgoing {
    /// A body of these bytes.
    pub(super) fn whole(bytes: Vec<u8>) -> Outgoing {
        if bytes.is_empty() {
            return Outgoing::Whole(None);
        }
        Outgoing::Whole(Some(Bytes::from(bytes)))
    }

    /// Says how many bytes the parts have together. If the writer ends earlier, the body is broken off.
    pub(super) fn has_length(&mut self, length: u64) {
        if let Outgoing::Parts { left, .. } = self {
            *left = Some(length);
        }
    }

    /// Whether a writer sends the body.
    pub(super) fn is_in_parts(&self) -> bool {
        matches!(self, Outgoing::Parts { .. })
    }
}

/// A body that was broken off, or a request that cannot be answered: hyper ends the connection.
#[derive(Debug)]
pub(super) struct Broken;

impl fmt::Display for Broken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the body ended before it was complete")
    }
}

impl Error for Broken {}

impl Body for Outgoing {
    type Data = Bytes;
    type Error = Broken;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Broken>>> {
        match self.get_mut() {
            Outgoing::Whole(bytes) => Poll::Ready(bytes.take().map(|bytes| Ok(Frame::data(bytes)))),
            Outgoing::Parts {
                parts,
                broken,
                left,
                breaks,
                watch,
            } => match parts.poll_recv(context) {
                Poll::Ready(Some(bytes)) => {
                    let count = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
                    *left = left.map(|left| left.saturating_sub(count));
                    Poll::Ready(Some(Ok(Frame::data(bytes))))
                }
                Poll::Ready(None)
                    if broken.load(Ordering::Relaxed) || left.is_some_and(|left| left > 0) =>
                {
                    let breaks = breaks.get_or_insert_with(|| Box::pin(time::sleep(GOES_OUT)));
                    ready!(breaks.as_mut().poll(context));
                    // The program broke it off, and not the client.
                    if let Some(watch) = watch {
                        watch.sent();
                    }
                    Poll::Ready(Some(Err(Broken)))
                }
                Poll::Ready(None) => {
                    if let Some(watch) = watch {
                        watch.sent();
                    }
                    Poll::Ready(None)
                }
                Poll::Pending => Poll::Pending,
            },
        }
    }

    fn is_end_stream(&self) -> bool {
        matches!(self, Outgoing::Whole(None))
    }

    fn size_hint(&self) -> SizeHint {
        match self {
            Outgoing::Whole(Some(bytes)) => {
                SizeHint::with_exact(u64::try_from(bytes.len()).unwrap_or(u64::MAX))
            }
            Outgoing::Whole(None) => SizeHint::with_exact(0),
            Outgoing::Parts { .. } => SizeHint::default(),
        }
    }
}
