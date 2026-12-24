//! The requests of a connection that are open, until their answers were sent.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Instant;

use hyper::body::{Body, Bytes, Frame, SizeHint};
use hyper::{Response, StatusCode};

use crate::outgoing::{Broken, Outgoing};

/// The requests of a connection that are open.
pub(crate) struct Requests {
    pub(crate) open: usize,
    /// When the last one ended, or the connection began.
    pub(crate) since: Instant,
    /// Whether one came at all.
    came: bool,
}

/// The requests of a connection, which its tasks share.
pub(crate) type Shared = Arc<Mutex<Requests>>;

/// A request that is open until the body of its answer was sent, or broke off.
pub(crate) struct Busy(Option<Shared>);

impl Busy {
    pub(crate) fn new(requests: &Shared) -> Busy {
        let mut found = requests.lock().unwrap_or_else(PoisonError::into_inner);
        found.open += 1;
        found.came = true;
        drop(found);
        Busy(Some(Arc::clone(requests)))
    }

    /// The request never ends, because its connection goes on in another protocol.
    fn stay(&mut self) {
        self.0 = None;
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let Some(requests) = &self.0 else {
            return;
        };
        let mut found = requests.lock().unwrap_or_else(PoisonError::into_inner);
        found.open = found.open.saturating_sub(1);
        found.since = Instant::now();
    }
}

/// The body of an answer, whose request is open until this is dropped.
pub(crate) struct Answer {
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

impl Requests {
    /// None, on a connection that begins now.
    pub(crate) fn none() -> Shared {
        Arc::new(Mutex::new(Requests {
            open: 0,
            since: Instant::now(),
            came: false,
        }))
    }

    /// Whether no request came yet.
    pub(crate) fn is_unused(requests: &Shared) -> bool {
        !requests.lock().unwrap_or_else(PoisonError::into_inner).came
    }

    /// Whether a request is open.
    pub(crate) fn is_busy(requests: &Shared) -> bool {
        requests.lock().unwrap_or_else(PoisonError::into_inner).open > 0
    }
}

/// Counts a request as open while `answering` works on it, and until the body of its answer was sent.
pub(crate) fn counted<Answering>(
    requests: &Shared,
    answering: Answering,
) -> impl Future<Output = Result<Response<Answer>, Broken>> + use<Answering>
where
    Answering: Future<Output = Result<Response<Outgoing>, Broken>>,
{
    let mut busy = Busy::new(requests);
    async move {
        let answer = answering.await?;
        if answer.status() == StatusCode::SWITCHING_PROTOCOLS {
            busy.stay();
        }
        Ok(answer.map(|body| Answer { body, _busy: busy }))
    }
}
