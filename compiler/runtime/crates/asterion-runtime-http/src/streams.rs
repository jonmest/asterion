//! Bodies that the program reads in parts: the answers of the client, and the bodies of requests
//! of a server in parts, which have the number of their request. A number is never used again.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_io::reactor::{self, Waited};
use asterion_runtime_io::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::bytes;
use http_body_util::BodyExt;
use hyper::body::{Bytes, Incoming};
use tokio::sync::Mutex as Lock;

use crate::client::AnswerBody;
use crate::problems::{self, HttpProblem};
use crate::server::answers;

/// Whose body a stream reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// The answer to a request of the client.
    Answer,
    /// A request of a server in parts.
    Request,
}

/// Where the bytes of a body come from.
enum Body {
    /// A body of hyper, which a server reads in parts.
    Incoming(Incoming),
    /// An answer of the client, decoded as it is read.
    Answer(AnswerBody),
}

/// A body that is read.
struct Reading {
    body: Body,
    /// What came and was not read yet.
    buffered: Bytes,
    ended: bool,
}

/// A stream that is open.
struct Open {
    url: String,
    source: Source,
    reading: Lock<Reading>,
}

/// The streams that are open, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Open>>> = Mutex::new(BTreeMap::new());

/// The last number that a stream or a waiting request got.
static LAST: AtomicU64 = AtomicU64::new(0);

/// A new number for a stream or a waiting request.
pub(super) fn next_number() -> u64 {
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// Keeps `body` as the open stream `number`.
pub(super) fn keep(number: u64, url: &str, body: Incoming, source: Source) {
    insert(number, url, Body::Incoming(body), source);
}

/// Keeps the answer `body` of the client as the open stream `number`.
pub(super) fn keep_answer(number: u64, url: &str, body: AnswerBody) {
    insert(number, url, Body::Answer(body), Source::Answer);
}

/// Keeps a body as the open stream `number`.
fn insert(number: u64, url: &str, body: Body, source: Source) {
    let reading = Reading {
        body,
        buffered: Bytes::new(),
        ended: false,
    };
    let open = Open {
        url: url.to_owned(),
        source,
        reading: Lock::new(reading),
    };
    let mut streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    streams.insert(number, Arc::new(open));
}

/// `Http.read(stream, count)`: the next bytes, at most `count`, and none at the end.
pub fn read(stream: u64, count: u64) -> Pair {
    let number = objects::field(stream, 0);
    let found = {
        let streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        streams.get(&number).map(Arc::clone)
    };
    let Some(found) = found else {
        if answers::is_waiting(number) {
            failure::panic(
                "the body of this request was read whole: `serve_in_parts` gives it in parts",
            )
        }
        failure::panic("the stream was closed")
    };
    let url = found.url.clone();
    if count == 0 {
        return results::answer(Waited::Done(()), |()| results::ok_object(bytes::array(&[])));
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let waited = reactor::wait(async move {
        let mut reading = found.reading.lock().await;
        next(&mut reading, count, found.source).await
    });
    results::answer(waited, |read| match read {
        Ok(bytes) => results::ok_object(bytes::array(&bytes)),
        Err(problem) => problem.failure(&url),
    })
}

/// The next bytes of a body, at most `count`.
async fn next(reading: &mut Reading, count: usize, source: Source) -> Result<Bytes, HttpProblem> {
    if !reading.buffered.is_empty() {
        let taken = count.min(reading.buffered.len());
        return Ok(reading.buffered.split_to(taken));
    }
    while !reading.ended {
        let frame = match &mut reading.body {
            Body::Incoming(body) => body.frame().await.map(|frame| match frame {
                Ok(frame) => Ok(frame),
                Err(error) => Err(match source {
                    Source::Answer => problems::of_hyper(&error),
                    Source::Request => HttpProblem::client_gone(),
                }),
            }),
            Body::Answer(body) => body.frame().await,
        };
        match frame {
            None => reading.ended = true,
            Some(Err(problem)) => {
                reading.ended = true;
                return Err(problem);
            }
            Some(Ok(frame)) => {
                let Ok(mut data) = frame.into_data() else {
                    continue;
                };
                if data.len() > count {
                    reading.buffered = data.split_off(count);
                }
                if !data.is_empty() {
                    return Ok(data);
                }
            }
        }
    }
    Ok(Bytes::new())
}

/// `Http.close(stream)`: stops the transfer if the body has not ended. Closing a stream that was
/// closed is a panic.
pub fn close(stream: u64) {
    let number = objects::field(stream, 0);
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    if removed.is_none() {
        failure::panic("the stream was closed")
    }
}

/// Forgets the body of the request `number` of a server in parts, when its request function ends.
pub fn end_body(number: u64) {
    let mut streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if streams
        .get(&number)
        .is_some_and(|open| open.source == Source::Request)
    {
        streams.remove(&number);
    }
}
