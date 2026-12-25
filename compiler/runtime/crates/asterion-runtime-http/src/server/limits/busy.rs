//! A request is open until its answer was sent.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use asterion_runtime_io::places::{Busy, Seat};
use hyper::body::{Body, Bytes, Frame, SizeHint};
use hyper::{Response, StatusCode};

use crate::outgoing::{Broken, Outgoing};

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

/// Counts a request as open while `answering` works on it, and until the body of its answer was sent.
pub(crate) fn counted<Answering>(
    seat: &Arc<Seat>,
    answering: Answering,
) -> impl Future<Output = Result<Response<Answer>, Broken>> + use<Answering>
where
    Answering: Future<Output = Result<Response<Outgoing>, Broken>>,
{
    let mut busy = seat.another();
    async move {
        let answer = answering.await?;
        if answer.status() == StatusCode::SWITCHING_PROTOCOLS {
            busy.stay();
        }
        Ok(answer.map(|body| Answer { body, _busy: busy }))
    }
}
