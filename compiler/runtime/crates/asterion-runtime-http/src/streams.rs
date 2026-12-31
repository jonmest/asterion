//! Bodies that the program reads in parts: the answers of the client, and the bodies of requests
//! of a server in parts, which have the number of their request.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::bytes;
use http_body_util::BodyExt;
use hyper::body::{Bytes, Frame, Incoming};
use tokio::sync::Mutex as Lock;
use tokio::time;

use crate::client::{AnswerBody, Leaving, Limit};
use crate::io::upgraded::Came;
use crate::problems::{About, HttpProblem};
use crate::server::answers;
use crate::server::arrived::SILENCE;
use crate::server::ending::gone::Gone;
use crate::server::limits::unread::Unread;

/// Where the bytes of a body come from.
enum Body {
    /// A request of a server in parts.
    Request(Incoming),
    /// An answer of the client, decoded as it is read.
    Answer(AnswerBody),
    /// A connection that goes on in another protocol.
    Connection(Came),
}

/// Whether a body has ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    NotYet,
    Ended,
    /// And the program knows it.
    Told,
}

/// A body that is read.
struct Reading {
    body: Body,
    /// What came and was not read yet.
    buffered: Bytes,
    end: End,
    /// How many bytes came, and how long the program waited for them.
    came: usize,
    waited: Duration,
}

impl Reading {
    /// How long the client of a server may still take: it has to send something every 10 seconds, and in all that time at
    /// least 240 bytes in a second, so that one that sends byte by byte does not hold a request for hours.
    fn patience(&self) -> Duration {
        let bytes = u32::try_from(self.came / BYTES_IN_A_SECOND).unwrap_or(u32::MAX);
        let allowed = SILENCE.saturating_add(Duration::from_secs(1).saturating_mul(bytes));
        allowed.saturating_sub(self.waited).min(SILENCE)
    }
}

/// The slowest client that a server waits for.
const BYTES_IN_A_SECOND: usize = 240;

/// Whose body a stream is.
enum Of {
    /// Of a request of a server, so it ends with its request function. A body, but not a connection,
    /// knows whether its client went away.
    Request(Option<OfRequest>),
    /// Of an answer to the client.
    Client(OfClient),
}

/// What the server knows of the body of a request.
pub(super) struct OfRequest {
    /// Whether its client went away.
    pub(super) gone: Arc<Gone>,
    /// Whether the body was read to its end.
    pub(super) unread: Unread,
}

/// What the client knows of the body of an answer.
pub(crate) struct OfClient {
    /// What closes its connection, if it has one of its own.
    pub(crate) leaving: Option<Leaving>,
    /// How long it may take.
    pub(crate) limit: Limit,
}

/// A stream that is open.
struct Open {
    about: About,
    of: Of,
    reading: Lock<Reading>,
}

impl Drop for Open {
    /// The server learns at once that nobody reads an answer any more that did not come whole.
    fn drop(&mut self) {
        let reading = self.reading.get_mut();
        let is_cut = match &reading.body {
            Body::Answer(body) => reading.end == End::NotYet && !body.is_whole(),
            // The writer of a connection closes it.
            Body::Request(_) | Body::Connection(_) => false,
        };
        if let Of::Client(of) = &mut self.of
            && let Some(leaving) = of.leaving.take()
        {
            if is_cut {
                leaving.leave();
            } else {
                leaving.is_read();
            }
        }
    }
}

/// The streams that are open, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Open>>> = Mutex::new(BTreeMap::new());

/// Keeps the body of the request `number` of a server in parts as an open stream.
pub(super) fn keep_request(number: u64, url: &str, body: Incoming, of: OfRequest) {
    insert(
        number,
        About::server(url),
        Body::Request(body),
        Of::Request(Some(of)),
    );
}

/// Keeps what comes from the connection of the request `number` in place of its body.
pub(super) fn keep_connection(number: u64, url: &str, came: Came) {
    insert(
        number,
        About::server(url),
        Body::Connection(came),
        Of::Request(None),
    );
}

/// Keeps what comes from a connection of the client as the open stream `number`.
pub(super) fn keep_client_connection(number: u64, about: About, came: Came) {
    let of = OfClient {
        leaving: None,
        limit: Limit::None,
    };
    insert(number, about, Body::Connection(came), Of::Client(of));
}

/// Keeps the answer `body` of the client as the open stream `number`.
pub(super) fn keep_answer(number: u64, about: About, body: AnswerBody, of: OfClient) {
    insert(number, about, Body::Answer(body), Of::Client(of));
}

/// Keeps a body as the open stream `number`.
fn insert(number: u64, about: About, body: Body, of: Of) {
    let reading = Reading {
        body,
        buffered: Bytes::new(),
        end: End::NotYet,
        came: 0,
        waited: Duration::ZERO,
    };
    let open = Open {
        about,
        of,
        reading: Lock::new(reading),
    };
    let mut streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    streams.insert(number, Arc::new(open));
}

/// The message of the panic for the use of a stream that was closed.
const CLOSED: &str = "this body was already read or closed: it can be read only once, so keep it \
                      in an array if you need it twice";

/// Why the body of a request cannot be read again after its end. A second loop would find nothing without a word
/// otherwise. It is a failure and no panic, because a server that throws away the rest of a body asks as well.
const READ: &str = "the body of this request was already read: it can be read only once, so keep \
                    it in an array if you need it twice";

/// `Http.download(incoming, count)`, or the same for the body of a request of a server: the next bytes, at most
/// `count`, and none at the end.
pub fn read(stream: u64, count: u64) -> Pair {
    let number = objects::field(stream, 0);
    let found = {
        let streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        streams.get(&number).map(Arc::clone)
    };
    let Some(found) = found else {
        return failure::raised(CLOSED);
    };
    let about = found.about.clone();
    if count == 0 {
        return results::answer(Waited::Done(()), |()| results::ok_object(bytes::array(&[])));
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let waited = reactor::wait(Work::BodyRead, async move {
        let mut reading = found.reading.lock().await;
        match &found.of {
            Of::Request(None) => next(&mut reading, count).await,
            Of::Request(Some(of)) => of_request(&mut reading, count, of, number).await,
            Of::Client(OfClient { leaving, limit }) => {
                let read = limit.of(next(&mut reading, count)).await;
                if let (Err(HttpProblem::TimedOut), Some(leaving)) = (&read, leaving) {
                    leaving.is_late();
                }
                if reading.end != End::NotYet
                    && let Some(leaving) = leaving
                {
                    if read.is_ok() {
                        leaving.is_read();
                    } else {
                        leaving.leave();
                    }
                }
                read
            }
        }
    });
    results::answer(waited, |read| match read {
        Ok(bytes) => results::ok_object(bytes::array(&bytes)),
        Err(problem) => problem.failure(&about),
    })
}

/// How many bytes of the body of a request a program reads at once in parts. If it wants more, it wants the whole body.
const PART: usize = 64 * 1024;

/// The next bytes of the body of the request `number` of a server. If the program wants the whole body, this waits until
/// it is here or has `count` bytes: in the program each byte takes eight, and a client can take long for a body.
async fn of_request(
    reading: &mut Reading,
    count: usize,
    of: &OfRequest,
    number: u64,
) -> Result<Bytes, HttpProblem> {
    if reading.end == End::Told && reading.came > 0 {
        return Err(HttpProblem::Other(READ.to_owned()));
    }
    let mut whole = Vec::new();
    loop {
        let begun = Instant::now();
        let patience = reading.patience();
        let read = time::timeout(patience, next(reading, count - whole.len())).await;
        reading.waited += begun.elapsed();
        if reading.end != End::NotYet {
            of.unread.is_read();
        }
        let part = read.unwrap_or_else(|_| {
            answers::cut_off(number);
            of.gone.left();
            Err(HttpProblem::client_gone())
        })?;
        if part.is_empty() {
            reading.end = End::Told;
        }
        if count <= PART {
            return Ok(part);
        }
        whole.extend_from_slice(&part);
        if part.is_empty() || whole.len() >= count {
            return Ok(Bytes::from(whole));
        }
    }
}

/// The next bytes of a body, at most `count`.
async fn next(reading: &mut Reading, count: usize) -> Result<Bytes, HttpProblem> {
    if !reading.buffered.is_empty() {
        let taken = count.min(reading.buffered.len());
        return Ok(reading.buffered.split_to(taken));
    }
    while reading.end == End::NotYet {
        let frame = match &mut reading.body {
            Body::Request(body) => {
                let frame = body.frame().await;
                frame.map(|frame| frame.map_err(|_| HttpProblem::client_gone()))
            }
            Body::Answer(body) => body.frame().await,
            Body::Connection(came) => came.recv().await.map(|bytes| Ok(Frame::data(bytes))),
        };
        match frame {
            None => reading.end = End::Ended,
            Some(Err(problem)) => {
                reading.end = End::Ended;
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
                    reading.came += data.len();
                    return Ok(data);
                }
            }
        }
    }
    Ok(Bytes::new())
}

/// `Http.drop_answer(incoming)`: stops the transfer if the body has not ended. Closing a stream that was
/// closed is a panic.
#[must_use]
pub fn close(stream: u64) -> Pair {
    let number = objects::field(stream, 0);
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    if removed.is_none() {
        return failure::raised(CLOSED);
    }
    results::unit()
}

/// Closes the stream `number` if it is open, when the last reference to it went.
pub(crate) fn unused(number: u64) {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    drop(removed);
}

/// Forgets the body of the request `number` of a server in parts, when its request function ends.
pub fn end_body(number: u64) {
    let mut streams = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if streams
        .get(&number)
        .is_some_and(|open| matches!(open.of, Of::Request(_)))
    {
        streams.remove(&number);
    }
}
