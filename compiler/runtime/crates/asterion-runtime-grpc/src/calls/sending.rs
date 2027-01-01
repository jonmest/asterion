//! Sends the body of a call. A task of Tokio has the stream, because it waits for two things at once:
//! for what the program sends, and for the other side to end the call. A message goes to it when the
//! one before went out, so a slow reader makes the program wait.

use std::future::{Future, poll_fn};
use std::sync::Arc;
use std::task::Poll;

use asterion_runtime_io::race;
use bytes::Bytes;
use h2::SendStream;
use h2::server::SendResponse;
use http::{HeaderMap, HeaderValue, Response, StatusCode};
use tokio::sync::{OwnedSemaphorePermit, mpsc, watch};

use crate::calls::untaken::Untaken;
use crate::status::{self, Status};

/// What the program sends.
#[derive(Debug)]
pub(crate) enum Part {
    /// The headers of the answer of a server, before its first message.
    Head(HeaderMap),
    Message(Bytes),
    /// The end: with the status and headers for an answer, and without them for a request.
    End(Option<Box<Status>>),
}

/// How a call goes on, for those who wait for its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Open,
    /// It ended as it should.
    Ended,
    /// The other side ended it, or the connection broke.
    Left,
}

/// Tells how a call goes on.
pub(crate) type Telling = Arc<watch::Sender<State>>;

/// What a stream is sent through: that of a request, or of an answer that may not have begun.
pub(crate) enum Body {
    Request(SendStream<Bytes>),
    Answer(Answer),
}

/// What an answer is sent through.
pub(crate) struct Answer {
    pub(crate) respond: SendResponse<Bytes>,
    /// The stream of its messages, once it began.
    pub(crate) stream: Option<SendStream<Bytes>>,
    /// Whether its messages are made smaller with gzip, as those of the request.
    pub(crate) is_small: bool,
    /// The answers of the server whose clients take nothing.
    pub(crate) untaken: Arc<Untaken>,
    /// The place of the call among those that the server takes at once, until all before its end was taken.
    pub(crate) place: Option<OwnedSemaphorePermit>,
}

/// Sends the parts that come until the end, or until `closed`. Says how the call ended.
pub(crate) async fn run(
    mut body: Body,
    mut parts: mpsc::Receiver<Part>,
    telling: Telling,
    closed: impl Future<Output = ()>,
) {
    let state = match race::unless(sent(&mut body, &mut parts), closed).await {
        Some(Some(())) => State::Ended,
        Some(None) | None => State::Left,
    };
    // A request that was sent whole is not over: its answer comes.
    let is_answer = matches!(body, Body::Answer(..));
    if is_answer || state == State::Left {
        telling.send_replace(state);
    }
    if state == State::Left {
        body.cancel();
    }
}

/// Sends the parts. `None` if the other side ended the call, or the program went without an end.
async fn sent(body: &mut Body, parts: &mut mpsc::Receiver<Part>) -> Option<()> {
    loop {
        match next(body, parts).await? {
            Part::Head(headers) => body.begin(headers)?,
            Part::Message(bytes) => {
                if matches!(body, Body::Answer(Answer { stream: None, .. })) {
                    body.begin(HeaderMap::new())?;
                }
                body.message(bytes).await?;
            }
            Part::End(status) => return body.end(status),
        }
    }
}

/// The next part, or `None` if the other side ended the call before it came.
async fn next(body: &mut Body, parts: &mut mpsc::Receiver<Part>) -> Option<Part> {
    poll_fn(|context| {
        if let Poll::Ready(part) = parts.poll_recv(context) {
            return Poll::Ready(part);
        }
        let ended = match body {
            Body::Request(stream)
            | Body::Answer(Answer {
                stream: Some(stream),
                ..
            }) => stream.poll_reset(context),
            Body::Answer(answer) => answer.respond.poll_reset(context),
        };
        ended.map(|_| None)
    })
    .await
}

/// The status of an answer as headers.
fn trailers(status: Status) -> HeaderMap {
    let mut trailers = status.trailers;
    trailers.insert(status::CODE, HeaderValue::from(status.code));
    trailers.remove(status::MESSAGE);
    if !status.message.is_empty()
        && let Ok(message) = HeaderValue::from_str(status::escaped(&status.message).as_ref())
    {
        trailers.insert(status::MESSAGE, message);
    }
    trailers
}

impl Answer {
    /// The headers that the answer to every call has.
    fn head(&self, mut headers: HeaderMap) -> Response<()> {
        let own = [
            ("content-type", "application/grpc"),
            ("grpc-accept-encoding", "gzip"),
        ];
        for (name, value) in own {
            headers.insert(name, HeaderValue::from_static(value));
        }
        if self.is_small {
            headers.insert("grpc-encoding", HeaderValue::from_static("gzip"));
        }
        let mut response = Response::new(());
        *response.status_mut() = StatusCode::OK;
        *response.headers_mut() = headers;
        response
    }
}

impl Body {
    /// Sends the headers of an answer.
    fn begin(&mut self, headers: HeaderMap) -> Option<()> {
        if let Body::Answer(answer) = self
            && answer.stream.is_none()
        {
            let head = answer.head(headers);
            answer.stream = Some(answer.respond.send_response(head, false).ok()?);
        }
        Some(())
    }

    /// Sends a message, in as many pieces as the other side has room for.
    async fn message(&mut self, bytes: Bytes) -> Option<()> {
        let (stream, untaken) = match self {
            Body::Request(stream) => (stream, None),
            Body::Answer(answer) => (answer.stream.as_mut()?, Some(&answer.untaken)),
        };
        let mut left = bytes;
        while !left.is_empty() {
            stream.reserve_capacity(left.len());
            let room = poll_fn(|context| stream.poll_capacity(context));
            let room = match untaken {
                Some(untaken) => untaken.room(room).await?,
                None => room.await,
            };
            let room = room?.ok()?;
            let piece = left.split_to(room.min(left.len()));
            stream.send_data(piece, false).ok()?;
        }
        Some(())
    }

    fn end(&mut self, status: Option<Box<Status>>) -> Option<()> {
        match self {
            Body::Request(stream) => stream.send_data(Bytes::new(), true).ok(),
            Body::Answer(answer) => {
                // Whoever hears the end can make the next call at once, and it finds this place.
                drop(answer.place.take());
                let trailers = trailers(*status?);
                if let Some(stream) = &mut answer.stream {
                    return stream.send_trailers(trailers).ok();
                }
                // An answer without a message has its status in its first and only headers.
                let head = answer.head(trailers);
                answer.respond.send_response(head, true).ok().map(drop)
            }
        }
    }

    fn cancel(&mut self) {
        match self {
            Body::Request(stream) => stream.send_reset(h2::Reason::CANCEL),
            Body::Answer(answer) => answer.respond.send_reset(h2::Reason::CANCEL),
        }
    }
}
