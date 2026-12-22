//! Bodies that the program reads in parts: the answers of the client, and the bodies of requests
//! of a server in parts, which have the number of their request.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_io::reactor::{self, Waited};
use asterion_runtime_io::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::bytes;
use http_body_util::BodyExt;
use hyper::body::{Bytes, Frame, Incoming};
use tokio::sync::Mutex as Lock;
use tokio::time;

use crate::client::{AnswerBody, Leaving};
use crate::io::upgraded::Came;
use crate::kept;
use crate::problems::HttpProblem;
use crate::server::answers;
use crate::server::arrived::SILENCE;
use crate::server::gone::Gone;

/// Where the bytes of a body come from.
enum Body {
    /// A request of a server in parts.
    Request(Incoming),
    /// An answer of the client, decoded as it is read.
    Answer(AnswerBody),
    /// A connection that goes on in another protocol.
    Connection(Came),
}

/// A body that is read.
struct Reading {
    body: Body,
    /// What came and was not read yet.
    buffered: Bytes,
    ended: bool,
}

/// Whose body a stream is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    /// Of a request of a server, so it ends with its request function.
    Request,
    /// Of an answer to the client.
    Client,
}

/// A stream that is open.
struct Open {
    url: String,
    /// For the body of a request: what knows whether its client went away.
    gone: Option<Arc<Gone>>,
    /// Whose body it is.
    of: Of,
    /// For an answer of the client: what closes its connection.
    leaving: Option<Leaving>,
    reading: Lock<Reading>,
}

impl Drop for Open {
    /// The server learns at once that nobody reads an answer any more that did not come whole.
    fn drop(&mut self) {
        let reading = self.reading.get_mut();
        let is_whole = match &reading.body {
            Body::Request(_) => true,
            Body::Answer(body) => reading.ended || body.is_whole(),
            // Its writer closes it.
            Body::Connection(_) => true,
        };
        if let Some(leaving) = self.leaving.take_if(|_| !is_whole) {
            leaving.leave();
        }
    }
}

/// The streams that are open, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Open>>> = Mutex::new(BTreeMap::new());

/// Keeps the body of the request `number` of a server in parts as an open stream.
pub(super) fn keep_request(number: u64, url: &str, body: Incoming, gone: Arc<Gone>) {
    insert(
        number,
        url,
        Body::Request(body),
        Some(gone),
        Of::Request,
        None,
    );
}

/// Keeps what comes from the connection of the request `number` in place of its body.
pub(super) fn keep_connection(number: u64, url: &str, came: Came) {
    insert(number, url, Body::Connection(came), None, Of::Request, None);
}

/// Keeps what comes from a connection of the client as the open stream `number`.
pub(super) fn keep_client_connection(number: u64, url: &str, came: Came) {
    insert(number, url, Body::Connection(came), None, Of::Client, None);
}

/// Keeps the answer `body` of the client as the open stream `number`.
pub(super) fn keep_answer(number: u64, url: &str, body: AnswerBody, leaving: Option<Leaving>) {
    insert(number, url, Body::Answer(body), None, Of::Client, leaving);
}

/// Keeps a body as the open stream `number`.
fn insert(
    number: u64,
    url: &str,
    body: Body,
    gone: Option<Arc<Gone>>,
    of: Of,
    leaving: Option<Leaving>,
) {
    let reading = Reading {
        body,
        buffered: Bytes::new(),
        ended: false,
    };
    let open = Open {
        url: url.to_owned(),
        gone,
        of,
        leaving,
        reading: Lock::new(reading),
    };
    let mut streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    streams.insert(number, Arc::new(open));
}

/// `Http.read(stream, count)`, or the same for the body of a request of a server: the next bytes, at most `count`, and none at the end.
pub fn read(stream: u64, count: u64) -> Pair {
    let number = objects::field(stream, 0);
    let found = {
        let streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        streams.get(&number).map(Arc::clone)
    };
    let Some(found) = found else {
        failure::panic("the stream was closed")
    };
    let url = found.url.clone();
    if count == 0 {
        return results::answer(Waited::Done(()), |()| results::ok_object(bytes::array(&[])));
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let waited = reactor::wait(async move {
        let mut reading = found.reading.lock().await;
        let Some(gone) = &found.gone else {
            return next(&mut reading, count).await;
        };
        let read = time::timeout(SILENCE, next(&mut reading, count)).await;
        read.unwrap_or_else(|_| {
            answers::cut_off(number);
            gone.left();
            Err(HttpProblem::client_gone())
        })
    });
    results::answer(waited, |read| match read {
        Ok(bytes) => results::ok_object(bytes::array(&bytes)),
        Err(problem) => problem.failure(&url),
    })
}

/// The next bytes of a body, at most `count`.
async fn next(reading: &mut Reading, count: usize) -> Result<Bytes, HttpProblem> {
    if !reading.buffered.is_empty() {
        let taken = count.min(reading.buffered.len());
        return Ok(reading.buffered.split_to(taken));
    }
    while !reading.ended {
        let frame = match &mut reading.body {
            Body::Request(body) => {
                let frame = body.frame().await;
                frame.map(|frame| frame.map_err(|_| HttpProblem::client_gone()))
            }
            Body::Answer(body) => body.frame().await,
            Body::Connection(came) => came.recv().await.map(|bytes| Ok(Frame::data(bytes))),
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

/// Closes the stream `number` if it is open, when the last reference to its `Stream` went.
pub(crate) fn unused(number: u64) {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    drop(removed);
    kept::forget(number);
}

/// Forgets the body of the request `number` of a server in parts, when its request function ends.
pub fn end_body(number: u64) {
    let mut streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if streams
        .get(&number)
        .is_some_and(|open| open.of == Of::Request)
    {
        streams.remove(&number);
    }
}
