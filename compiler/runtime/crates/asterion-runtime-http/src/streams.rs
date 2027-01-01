//! Bodies that the program reads in parts: the answers of the client, and the bodies of requests
//! of a server in parts, which are in their request.

use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_io::handles::{self, Handle, HasHandle, Opened};
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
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
use crate::server::answers::Asked;
use crate::server::arrived::SILENCE;
use crate::server::ending::gone::Gone;
use crate::server::limits::unread::Unread;
use crate::shapes;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

impl HasHandle for Open {
    const HANDLE: Handle = Handle::Stream;
    const FIELD: u32 = 4;
}

/// The body of a request of a server, as the program can read it until the request function ends.
pub(super) struct RequestBody(Mutex<Readable>);

/// What a program that reads finds.
#[derive(Clone)]
enum Readable {
    /// The request came without a body, as most do. Nothing was made for it.
    Nothing,
    Open(Arc<Open>),
    Closed,
}

impl RequestBody {
    /// That of a request that came without one.
    pub(super) fn nothing() -> RequestBody {
        RequestBody(Mutex::new(Readable::Nothing))
    }

    /// A body in parts of the request for `url`.
    pub(super) fn new(url: Arc<str>, body: Incoming, of: OfRequest) -> RequestBody {
        let about = About::shared(url);
        let open = open(about, Body::Request(body), Of::Request(Some(of)));
        RequestBody(Mutex::new(Readable::Open(Arc::new(open))))
    }

    fn lock(&self) -> MutexGuard<'_, Readable> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts what comes from the connection of the request in the place of its body.
    pub(super) fn goes_on(&self, url: Arc<str>, came: Came) {
        let open = open(
            About::shared(url),
            Body::Connection(came),
            Of::Request(None),
        );
        *self.lock() = Readable::Open(Arc::new(open));
    }

    /// Forgets the body, when the request function ends or nobody has the request any more.
    pub(super) fn end(&self) {
        let ended = mem::replace(&mut *self.lock(), Readable::Closed);
        drop(ended);
    }
}

/// What comes from a connection of the client, as an open stream.
pub(super) fn of_client_connection(about: About, came: Came) -> Opened {
    let of = OfClient {
        leaving: None,
        limit: Limit::None,
    };
    handles::opened(Arc::new(open(
        about,
        Body::Connection(came),
        Of::Client(of),
    )))
}

/// The answer `body` of the client as an open stream.
pub(super) fn of_answer(about: About, body: AnswerBody, of: OfClient) -> Opened {
    handles::opened(Arc::new(open(about, Body::Answer(body), Of::Client(of))))
}

/// A body from which nothing was read yet.
fn open(about: About, body: Body, of: Of) -> Open {
    let reading = Reading {
        body,
        buffered: Bytes::new(),
        end: End::NotYet,
        came: 0,
        waited: Duration::ZERO,
    };
    Open {
        about,
        of,
        reading: Lock::new(reading),
    }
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
    if let Some(stop) = reactor::stops() {
        return stop;
    }
    let asked = handles::find::<Asked>(stream);
    let readable = match &asked {
        Some(asked) => asked.body.lock().clone(),
        None => handles::find(stream).map_or(Readable::Closed, Readable::Open),
    };
    let found = match readable {
        Readable::Open(found) => found,
        Readable::Nothing => {
            return Pair {
                value: results::ok_object(shapes::empty_bytes()),
                status: 0,
            };
        }
        Readable::Closed => return failure::raised(CLOSED),
    };
    if count == 0 {
        return results::answer(Waited::Done(()), |()| {
            results::ok_object(shapes::empty_bytes())
        });
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let waited = reactor::wait(Work::BodyRead, async move {
        let mut reading = found.reading.lock().await;
        let read = match &found.of {
            Of::Request(None) => next(&mut reading, count).await.map(Part::One),
            Of::Request(Some(of)) => of_request(&mut reading, count, of, asked.as_deref()).await,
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
                read.map(Part::One)
            }
        };
        read.map_err(|problem| (problem, found.about.clone()))
    });
    results::answer(waited, |read| match read {
        Ok(Part::One(part)) if part.is_empty() => results::ok_object(shapes::empty_bytes()),
        Ok(Part::One(part)) => results::ok_object(bytes::array(&part)),
        Ok(Part::Many(parts)) if parts.is_empty() => results::ok_object(shapes::empty_bytes()),
        Ok(Part::Many(parts)) => results::ok_object(bytes::joined(&parts)),
        Err((problem, about)) => problem.failure(&about),
    })
}

/// `HttpServer.discard_request(arrival, count)`: reads and throws away up to `count` bytes of
/// the body of a request of a server, and gives how many. It makes no array of bytes, so a body
/// that is refused or too large costs no temporary array of eight bytes for each byte.
pub fn discard(stream: u64, count: u64) -> Pair {
    if let Some(stop) = reactor::stops() {
        return stop;
    }
    let asked = handles::find::<Asked>(stream);
    let readable = match &asked {
        Some(asked) => asked.body.lock().clone(),
        None => handles::find(stream).map_or(Readable::Closed, Readable::Open),
    };
    let found = match readable {
        Readable::Open(found) => found,
        Readable::Nothing => return results::answer(Waited::Done(()), |()| results::ok_number(0)),
        Readable::Closed => return failure::raised(CLOSED),
    };
    if count == 0 {
        return results::answer(Waited::Done(()), |()| results::ok_number(0));
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let waited = reactor::wait(Work::BodyRead, async move {
        let mut reading = found.reading.lock().await;
        let dropped = match &found.of {
            Of::Request(Some(of)) => {
                discard_request(&mut reading, count, of, asked.as_deref()).await
            }
            _ => discard_next(&mut reading, count).await,
        };
        dropped.map_err(|problem| (problem, found.about.clone()))
    });
    results::answer(waited, |read| match read {
        Ok(dropped) => results::ok_number(u64::try_from(dropped).unwrap_or(u64::MAX)),
        Err((problem, about)) => problem.failure(&about),
    })
}

/// Reads and throws away the next bytes of the body of the request `asked`, with its patience.
async fn discard_request(
    reading: &mut Reading,
    count: usize,
    of: &OfRequest,
    asked: Option<&Asked>,
) -> Result<usize, HttpProblem> {
    if reading.end == End::Told && reading.came > 0 {
        return Err(HttpProblem::Other(READ.to_owned()));
    }
    let mut left = count;
    let mut dropped = 0usize;
    while left > 0 {
        let part = next_with_patience(reading, left, of, asked).await?;
        if part.is_empty() {
            reading.end = End::Told;
            return Ok(dropped);
        }
        let len = part.len();
        dropped = dropped.saturating_add(len);
        left = left.saturating_sub(len);
    }
    Ok(dropped)
}

/// Reads and throws away the next bytes of a body that has no patience of a server request.
async fn discard_next(reading: &mut Reading, count: usize) -> Result<usize, HttpProblem> {
    let mut left = count;
    let mut dropped = 0usize;
    while left > 0 {
        let part = next(reading, left).await?;
        if part.is_empty() {
            return Ok(dropped);
        }
        let len = part.len();
        dropped = dropped.saturating_add(len);
        left = left.saturating_sub(len);
    }
    Ok(dropped)
}

/// What a read of a body gave: one part, or several parts of a request that wanted many at once.
enum Part {
    One(Bytes),
    Many(Vec<Bytes>),
}

/// How many bytes of the body of a request a program reads at once in parts. If it wants more, it wants the whole body.
const PART: usize = 64 * 1024;

/// Parts of a body that wait for the rest of it. They are put together once, in the array of the program.
#[derive(Default)]
struct Parts {
    /// The first part, which is mostly all. It is kept aside, so that a body that comes in one part needs no vector.
    first: Option<Bytes>,
    /// Later parts as they came. Each of them keeps the memory that the connection read it into.
    whole: Vec<Bytes>,
    /// Bytes of small parts that came after those.
    small: Vec<u8>,
    length: usize,
}

impl Parts {
    /// A part that is smaller is copied, unless it is the first one, which is mostly all: otherwise a client that sends
    /// byte by byte would have the server keep many times what it sends.
    const LARGE: usize = 16 * 1024;

    fn add(&mut self, part: Bytes) {
        if part.is_empty() {
            return;
        }
        if self.first.is_none() {
            self.length = part.len();
            self.first = Some(part);
            return;
        }
        self.length += part.len();
        if part.len() >= Parts::LARGE {
            self.end_small();
            self.whole.push(part);
        } else {
            self.small.extend_from_slice(&part);
        }
    }

    fn end_small(&mut self) {
        if !self.small.is_empty() {
            self.whole.push(Bytes::from(mem::take(&mut self.small)));
        }
    }

    #[cfg(test)]
    fn all(mut self) -> Vec<Bytes> {
        self.end_small();
        let mut all = Vec::with_capacity(self.whole.len() + usize::from(self.first.is_some()));
        if let Some(first) = self.first {
            all.push(first);
        }
        all.extend(self.whole);
        all
    }

    /// The parts, as one part when there is only one, without a vector for it.
    fn into_part(mut self) -> Part {
        self.end_small();
        let first = self.first.take();
        if self.whole.is_empty() {
            return Part::One(first.unwrap_or_default());
        }
        let mut all = Vec::with_capacity(self.whole.len() + usize::from(first.is_some()));
        if let Some(first) = first {
            all.push(first);
        }
        all.extend(self.whole);
        Part::Many(all)
    }
}

/// The next bytes of the body of the request `asked` of a server. If the program wants the whole body, this waits until
/// it is here or has `count` bytes: in the program each byte takes eight, and a client can take long for a body.
async fn of_request(
    reading: &mut Reading,
    count: usize,
    of: &OfRequest,
    asked: Option<&Asked>,
) -> Result<Part, HttpProblem> {
    if reading.end == End::Told && reading.came > 0 {
        return Err(HttpProblem::Other(READ.to_owned()));
    }
    let mut parts = Parts::default();
    loop {
        let part = next_with_patience(reading, count - parts.length, of, asked).await?;
        let is_end = part.is_empty();
        if is_end {
            reading.end = End::Told;
        }
        parts.add(part);
        if is_end || count <= PART || parts.length >= count {
            return Ok(parts.into_part());
        }
    }
}

/// The next bytes that the server waits for with its patience, unless they are already here or the body ended.
async fn next_with_patience(
    reading: &mut Reading,
    count: usize,
    of: &OfRequest,
    asked: Option<&Asked>,
) -> Result<Bytes, HttpProblem> {
    let begun = Instant::now();
    let waits = reading.buffered.is_empty() && reading.end == End::NotYet;
    let read = if waits {
        let patience = reading.patience();
        time::timeout(patience, next(reading, count)).await
    } else {
        Ok(next(reading, count).await)
    };
    reading.waited += begun.elapsed();
    if reading.end != End::NotYet {
        of.unread.is_read();
    }
    read.unwrap_or_else(|_| {
        if let Some(asked) = asked {
            asked.cut_off();
        }
        of.gone.left();
        Err(HttpProblem::client_gone())
    })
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
    if handles::close::<Open>(stream).is_none() {
        return failure::raised(CLOSED);
    }
    results::unit()
}

/// Closes the stream of a `Held` if it is open, when the last reference to that went.
pub(crate) fn unused(held: u64) {
    drop(handles::take_back::<Open>(held));
}

#[cfg(test)]
mod tests {
    use hyper::body::Bytes;
    use tokio::sync::mpsc;

    use super::{Body, End, OfRequest, Part, Parts, Reading, discard_request};
    use crate::problems::HttpProblem;
    use crate::server::ending::gone::Gone;
    use crate::server::limits::unread::Unread;
    use asterion_runtime_io::reactor;

    // [PRG-184]
    #[test]
    fn small_parts_of_a_body_do_not_keep_the_memory_that_they_came_in() {
        let mut empty = Parts::default();
        empty.add(Bytes::new());
        assert!(empty.all().is_empty());
        let read = Bytes::from(vec![7; 40_000]);
        let mut parts = Parts::default();
        for (from, to) in [(0, 5), (5, 6), (6, 9), (9, 30_000), (30_000, 30_001)] {
            parts.add(read.slice(from..to));
        }
        parts.add(Bytes::new());
        assert_eq!(parts.length, 30_001);
        let all = parts.all();
        let lengths: Vec<usize> = all.iter().map(Bytes::len).collect();
        assert_eq!(lengths, [5, 4, 29_991, 1]);
        // The first part and the large one are where they were.
        assert_eq!(all.first().map(|part| part.as_ptr()), Some(read.as_ptr()));
        assert_ne!(
            all.get(1).map(|part| part.as_ptr()),
            Some(read.slice(5..6).as_ptr())
        );
    }

    // [PRG-18]
    #[test]
    fn one_part_of_a_body_stays_one_part_without_a_vector() {
        let read = Bytes::from(vec![7; 10]);
        let mut parts = Parts::default();
        parts.add(read.clone());
        match parts.into_part() {
            Part::One(part) => assert_eq!(part.as_ptr(), read.as_ptr()),
            Part::Many(_) => panic!("one part became several"),
        }
        let mut empty = Parts::default();
        empty.add(Bytes::new());
        let Part::One(part) = empty.into_part() else {
            panic!("no part became several");
        };
        assert!(part.is_empty());
    }

    // [PRG-18]
    #[test]
    fn a_discarded_body_is_read_without_making_arrays() {
        let (sender, came) = mpsc::channel(4);
        sender
            .try_send(Bytes::from_static(b"0123456789"))
            .expect("the channel has room");
        drop(sender);
        let mut reading = Reading {
            body: Body::Connection(came),
            buffered: Bytes::new(),
            end: End::NotYet,
            came: 0,
            waited: Default::default(),
        };
        let of = OfRequest {
            gone: Gone::new(),
            unread: Unread::default(),
        };
        reactor::tokio().block_on(async {
            assert_eq!(discard_request(&mut reading, 4, &of, None).await, Ok(4));
            assert_eq!(reading.buffered.len(), 6);
            assert_eq!(reading.end, End::NotYet);
            assert_eq!(discard_request(&mut reading, 100, &of, None).await, Ok(6));
            assert_eq!(reading.end, End::Told);
            assert!(reading.buffered.is_empty());
            assert!(matches!(
                discard_request(&mut reading, 100, &of, None).await,
                Err(HttpProblem::Other(_))
            ));
        });
    }
}
