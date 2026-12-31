//! Writers: the bodies in parts that a server answers with, or that the client sends (PRG-19).
//! A part waits until the other side took the one before, so a slow reader slows the writer.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::reactor::Stop;
use asterion_runtime_io::reactor::{self, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::bytes;
use hyper::Response;
use hyper::body::{Bytes, Incoming};
use tokio::sync::{mpsc, oneshot};
use tokio::time;

use crate::client::{self, Limit};
use crate::outgoing::Outgoing;
use crate::problems::{self, About, HttpProblem};
use crate::server::ending::gone::{Gone, Watch};

/// Why a request of the client failed, once it did, which the request and its writer share.
pub(super) type Failed = Arc<Mutex<Option<HttpProblem>>>;

/// The head of the answer to a request of the client, or why there is none.
pub(super) type Answered = Result<Response<Incoming>, HttpProblem>;

/// What the client knows of its request, whose answer comes later.
pub(super) struct Client {
    /// Why the request failed, once it did.
    pub(super) failure: Failed,
    /// The answer, until `reply` takes it.
    pub(super) reply: Option<oneshot::Receiver<Answered>>,
    /// Stops the request.
    pub(super) abort: Stop,
    /// How long the answer may take, from the end of the body on.
    pub(super) limit: Limit,
    /// Whether the request asks to go on in another protocol, so that the writer goes on after the
    /// answer.
    pub(super) goes_on: bool,
}

/// How long the client of a server may take none of the parts of its answer, before it counts as gone.
const STUCK: Duration = Duration::from_secs(60);

/// A body that is written.
pub(super) struct Writer {
    about: About,
    /// How long the other side may take for one part.
    patience: Option<Duration>,
    /// The client of a server that this answers.
    gone: Option<Arc<Gone>>,
    /// Takes the parts, until the body ends.
    parts: Option<mpsc::Sender<Bytes>>,
    broken: Arc<AtomicBool>,
    client: Option<Client>,
}

/// The writers that are open, by their number.
static OPEN: Mutex<BTreeMap<u64, Writer>> = Mutex::new(BTreeMap::new());

/// A new body in parts, and its writer, which is not kept yet. The body of a server watches
/// whether its client goes away.
fn writer(about: About, gone: Option<&Arc<Gone>>) -> (Outgoing, Writer) {
    let (sender, parts) = mpsc::channel(1);
    let broken = Arc::new(AtomicBool::new(false));
    let body = Outgoing::Parts {
        parts,
        broken: Arc::clone(&broken),
        left: None,
        breaks: None,
        watch: gone.map(|gone| Watch::new(Arc::clone(gone))),
    };
    let writer = Writer {
        about,
        patience: gone.is_some().then_some(STUCK),
        gone: gone.map(Arc::clone),
        parts: Some(sender),
        broken,
        client: None,
    };
    (body, writer)
}

/// Keeps a writer, and gives back its number.
fn keep(writer: Writer) -> u64 {
    let number = handles::number(Handle::Writer);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.insert(number, writer);
    number
}

/// A body in parts that a server answers the client at `from` with, and the number of its writer.
pub(super) fn for_server(from: &str, gone: &Arc<Gone>) -> (Outgoing, u64) {
    let (body, writer) = writer(About::server(from), Some(gone));
    (body, keep(writer))
}

/// The parts for a connection that goes on in another protocol, and the number of their writer.
pub(super) fn for_connection(url: &str) -> (mpsc::Receiver<Bytes>, u64) {
    let (parts, writer) = for_client_connection(About::server(url));
    (parts, keep(writer))
}

/// The same for a connection of the client, whose writer `keep_client` keeps.
pub(super) fn for_client_connection(about: About) -> (mpsc::Receiver<Bytes>, Writer) {
    let (sender, parts) = mpsc::channel(1);
    let writer = Writer {
        about,
        patience: Some(STUCK),
        gone: None,
        parts: Some(sender),
        broken: Arc::new(AtomicBool::new(false)),
        client: None,
    };
    (parts, writer)
}

/// Keeps the writer of a request of the client, whose server has to take each part in `patience`.
pub(super) fn keep_client(mut writer: Writer, client: Client, patience: Option<Duration>) -> u64 {
    writer.client = Some(client);
    writer.patience = patience;
    keep(writer)
}

/// A body in parts that the client sends, and the writer, which `keep_client` keeps.
pub(super) fn for_client(about: About) -> (Outgoing, Writer) {
    writer(about, None)
}

/// Forgets a writer whose answer could not be sent.
pub(super) fn forget(number: u64) {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.remove(&number);
    drop(open);
    handles::let_go(Handle::Writer, number);
}

/// How a program used a writer wrongly, which is a panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Misused {
    Stopped,
    BodyEnded,
    NoReply,
    ReplyTaken,
}

impl Misused {
    fn message(self) -> &'static str {
        match self {
            Misused::Stopped => "the writer was stopped",
            Misused::BodyEnded => "the body was ended already",
            Misused::NoReply => "an answer of a server has no reply",
            Misused::ReplyTaken => "the reply was taken already",
        }
    }
}

/// Uses the open writer of a `Writer`, or says how it is used wrongly.
fn with_writer<T>(
    writer: u64,
    using: impl FnOnce(&mut Writer) -> Result<T, Misused>,
) -> Result<T, Misused> {
    let number = objects::field(writer, 0);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.get_mut(&number).map_or(Err(Misused::Stopped), using)
}

/// A `Pair` of a value without a stop signal.
fn done(value: u64) -> Pair {
    Pair { value, status: 0 }
}

/// The failure of a writer whose other side does not take parts anymore: the client of a server
/// went away, the request of the client failed, or its connection that went on closed. A request
/// whose answer came takes no more parts, and that is no failure.
fn refused(about: &About, failed: Option<&(Failed, bool)>) -> u64 {
    let Some((failed, goes_on)) = failed else {
        return HttpProblem::client_gone().failure(about);
    };
    if *goes_on {
        return problems::other_side_closed().failure(about);
    }
    let problem = failed
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    problem.map_or_else(|| results::ok_number(0), |problem| problem.failure(about))
}

/// `HttpStream.send_part(out, bytes)` and `Http.upload(upload, bytes)`: waits until the other side can
/// take more.
#[must_use]
pub fn write(writer: u64, bytes: u64) -> Pair {
    let used = with_writer(writer, |found| {
        let Some(parts) = &found.parts else {
            return Err(Misused::BodyEnded);
        };
        let failed = found
            .client
            .as_ref()
            .map(|client| (Arc::clone(&client.failure), client.goes_on));
        let of_part = (found.about.clone(), found.patience, found.gone.clone());
        Ok((parts.clone(), of_part, failed))
    });
    let (parts, (about, patience, gone), failed) = match used {
        Ok(used) => used,
        Err(misused) => return failure::raised(misused.message()),
    };
    let bytes = bytes::to_vec(bytes);
    if bytes.is_empty() || parts.is_closed() {
        let value = if parts.is_closed() {
            refused(&about, failed.as_ref())
        } else {
            results::ok_number(0)
        };
        return done(value);
    }
    let waited = reactor::wait(Work::BodyWritten, async move {
        let sending = parts.send(Bytes::from(bytes));
        match patience {
            Some(patience) => time::timeout(patience, sending).await.ok(),
            None => Some(sending.await),
        }
    });
    results::answer(waited, |sent| match sent {
        Some(Ok(())) => results::ok_number(0),
        Some(Err(_)) => refused(&about, failed.as_ref()),
        None => {
            // Nobody waits for the next part either.
            if let Some(gone) = gone {
                gone.left();
            }
            HttpProblem::TimedOut.failure(&about)
        }
    })
}

/// `HttpStream.finish(out)`: ends the body, so the other side sees it whole.
#[must_use]
pub fn end(writer: u64) -> Pair {
    let ended = with_writer(writer, |found| {
        Ok(match found.parts.take() {
            Some(parts) if parts.is_closed() && found.client.is_none() => {
                HttpProblem::client_gone().failure(&found.about)
            }
            Some(_) | None => results::ok_number(0),
        })
    });
    match ended {
        Ok(value) => done(value),
        Err(misused) => failure::raised(misused.message()),
    }
}

/// `Http.reply(upload)`: ends the body of a request, unless its connection goes on in another
/// protocol, and waits for the answer.
#[must_use]
pub fn reply(writer: u64) -> Pair {
    let taken = with_writer(writer, |found| {
        let Some(client) = &mut found.client else {
            return Err(Misused::NoReply);
        };
        if !client.goes_on {
            found.parts = None;
        }
        let Some(answer) = client.reply.take() else {
            return Err(Misused::ReplyTaken);
        };
        Ok((answer, found.about.clone(), client.limit))
    });
    let (answer, about, limit) = match taken {
        Ok(taken) => taken,
        Err(misused) => return failure::raised(misused.message()),
    };
    let limit = limit.begun_now();
    let waited = reactor::wait(Work::Answer, limit.of(async { Ok(answer.await) }));
    results::answer(waited, |answered| match answered {
        Err(problem) => problem.failure(&about),
        Ok(answered) => match answered {
            Ok(Ok(response)) => client::stream_of(response, about, limit),
            Ok(Err(problem)) => problem.failure(&about),
            Err(_) => problems::other_side_closed().failure(&about),
        },
    })
}

/// `HttpStream.leave(out)` and `Http.drop_call(upload)`: a body that was not ended is broken off. Stopping a writer that was
/// stopped is a panic.
#[must_use]
pub fn stop(writer: u64) -> Pair {
    if remove(objects::field(writer, 0)) {
        done(0)
    } else {
        failure::raised(Misused::Stopped.message())
    }
}

/// Stops the writer `number` if it is open, when the last reference to its `Writer` went.
pub(crate) fn unused(number: u64) {
    remove(number);
}

/// Stops the writer `number`, and says whether it was open.
fn remove(number: u64) -> bool {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    let Some(removed) = removed else {
        return false;
    };
    if removed.parts.is_some() {
        removed.broken.store(true, Ordering::Relaxed);
    }
    if let Some(client) = removed.client {
        client.abort.stop();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{Gone, for_server, forget};

    #[test]
    fn a_writer_that_is_forgotten_is_gone() {
        let (_, number) = for_server("a:1", &Gone::new());
        forget(number);
        assert!(
            super::OPEN
                .lock()
                .is_ok_and(|open| !open.contains_key(&number))
        );
    }
}
