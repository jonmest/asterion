//! The answers of a server: whole, or a status and headers whose body follows in parts.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_io::{reactor, results};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::bytes;
use hyper::upgrade::OnUpgrade;
use hyper::{Response, StatusCode};
use tokio::sync::oneshot;

use super::arrived::Peer;
use super::ending::finishing;
use super::ending::gone::Gone;
use crate::io::upgraded;
use crate::outgoing::Outgoing;
use crate::problems::HttpProblem;
use crate::shapes::{self, Header};
use crate::{streams, writers};

/// A request that waits for its answer.
pub(crate) struct Waiting {
    /// Takes the answer, unless the connection of the request was cut off.
    answer: Option<oneshot::Sender<Response<Outgoing>>>,
    gone: Arc<Gone>,
    peer: Arc<Peer>,
    /// The connection itself, if the request asks to go on in another protocol.
    upgrade: Option<OnUpgrade>,
}

impl Waiting {
    /// A request whose answer `answer` takes.
    pub(crate) fn new(
        answer: oneshot::Sender<Response<Outgoing>>,
        gone: Arc<Gone>,
        peer: Arc<Peer>,
        upgrade: Option<OnUpgrade>,
    ) -> Waiting {
        Waiting {
            answer: Some(answer),
            gone,
            peer,
            upgrade,
        }
    }

    /// Sends the answer. A client that went away gets nothing.
    fn send(self, response: Response<Outgoing>) {
        if let Some(answer) = self.answer {
            drop(answer.send(response));
        }
    }
}

/// The status that says that the connection goes on in another protocol.
pub(crate) const GOES_ON: u64 = 101;

/// How many parts the table of waiting requests has, each with a lock of its own, so that the
/// threads that answer requests at once seldom wait for each other.
const PARTS: usize = 64;

/// The requests that wait for an answer, by their number, in the part of `number % PARTS`.
static WAITING: [Mutex<BTreeMap<u64, Waiting>>; PARTS] =
    [const { Mutex::new(BTreeMap::new()) }; PARTS];

/// The part of the table that has the request `number`, locked.
fn part(number: u64) -> MutexGuard<'static, BTreeMap<u64, Waiting>> {
    let index = usize::try_from(number).unwrap_or_default() % PARTS;
    match WAITING.get(index) {
        Some(part) => part.lock().unwrap_or_else(PoisonError::into_inner),
        None => failure::panic("a request has no part of the table"),
    }
}

/// Keeps a request that waits for its answer.
pub(crate) fn waits(number: u64, waiting: Waiting) {
    part(number).insert(number, waiting);
}

/// What watches whether the client of the waiting request `number` went away, if it waits.
pub(crate) fn watch_of(number: u64) -> Option<Arc<Gone>> {
    part(number)
        .get(&number)
        .map(|waiting| Arc::clone(&waiting.gone))
}

/// Whether the request `number` still waits for its answer.
pub(crate) fn is_waiting(number: u64) -> bool {
    part(number).contains_key(&number)
}

/// Cuts off the client of the request `number` if it waits: hyper closes the connection, and an
/// answer that still comes goes nowhere.
pub(crate) fn cut_off(number: u64) {
    if let Some(waiting) = part(number).get_mut(&number) {
        waiting.answer = None;
    }
}

/// Forgets the request `number` if it waits: its request function stopped without an answer, so
/// none comes. Hyper then closes the connection, if its client is still there.
pub(crate) fn forget(number: u64) {
    let forgotten = part(number).remove(&number);
    drop(forgotten);
}

/// The message of the panic for a second answer to a request.
const ANSWERED: &str = "the request was already answered";

/// Takes the request of an `Arrival` out of those that wait, if it was not answered.
fn take(arrival: u64) -> Option<Waiting> {
    let number = objects::field(arrival, 0);
    part(number).remove(&number)
}

/// A response of hyper, if its status and headers can be sent.
fn response(status: u64, headers: &[Header], body: Outgoing) -> Option<Response<Outgoing>> {
    let mut response = with_status(status, body)?;
    shapes::into_map(headers, response.headers_mut())?;
    Some(response)
}

/// A response of hyper without headers, if its status can be sent. One below 200 is no answer: the client goes on
/// waiting. Only [`go_on`] has one, after which the connection is no longer one of HTTP.
fn with_status(status: u64, body: Outgoing) -> Option<Response<Outgoing>> {
    let status = StatusCode::from_u16(u16::try_from(status).ok()?).ok()?;
    if status.is_informational() {
        return None;
    }
    let mut response = Response::new(body);
    *response.status_mut() = status;
    Some(response)
}

/// The response of hyper for a `Response`, if its status and headers can be sent.
fn whole_response(response: u64) -> Option<Response<Outgoing>> {
    let status = objects::field(response, 0);
    let body = bytes::to_vec(objects::field(response, 2));
    let mut made = with_status(status, Outgoing::whole(body))?;
    shapes::into_map_of(objects::field(response, 1), made.headers_mut())?;
    Some(made)
}

/// The same for the request of an `Arrival`, which goes on to wait for an answer.
fn unsent(arrival: u64, waiting: Waiting) -> Pair {
    let from = Arc::clone(&waiting.peer.from);
    waits(objects::field(arrival, 0), waiting);
    unsendable(&from)
}

/// The failure of an answer whose status or headers cannot be sent.
fn unsendable(from: &str) -> Pair {
    let problem = HttpProblem::Other("the answer could not be sent".to_owned());
    Pair {
        value: problem.failure_at(from),
        status: 0,
    }
}

/// `HttpServer.send_answer(arrival, response)`. A client that went away gets nothing, and that is no
/// failure. After an answer that cannot be sent, the request still waits for one that can.
#[must_use]
pub fn answer(arrival: u64, response: u64) -> Pair {
    let Some(waiting) = take(arrival) else {
        return failure::raised(ANSWERED);
    };
    let Some(made) = whole_response(response) else {
        return unsent(arrival, waiting);
    };
    waiting.send(made);
    Pair {
        value: results::ok_number(0),
        status: 0,
    }
}

/// `HttpStream.begin(arrival, status, headers)`: sends the status and headers, and gives back the
/// writer of the body. After the status 101, the writer and the body of the request are those of
/// the connection itself.
#[must_use]
pub fn begin(arrival: u64, status: u64, headers: u64) -> Pair {
    let Some(mut waiting) = take(arrival) else {
        return failure::raised(ANSWERED);
    };
    if status == GOES_ON {
        let number = objects::field(arrival, 0);
        finishing::begins(number, &waiting.gone);
        return match waiting.upgrade.take() {
            Some(upgrade) => go_on(number, waiting, upgrade, headers),
            None => unsendable(&waiting.peer.from),
        };
    }
    let headers = shapes::header_list(headers);
    if finishing::is_endless(status, &headers) {
        finishing::begins(objects::field(arrival, 0), &waiting.gone);
    }
    let (body, writer) = writers::for_server(&waiting.peer.from, &waiting.gone);
    let Some(made) = response(status, &headers, body) else {
        writers::forget(writer);
        return unsent(arrival, waiting);
    };
    waiting.send(made);
    Pair {
        value: results::ok_object(shapes::outgoing(writer)),
        status: 0,
    }
}

/// Sends the answer 101 to the request `number`, and gives the connection to the program.
fn go_on(number: u64, waiting: Waiting, upgrade: OnUpgrade, headers: u64) -> Pair {
    let from = Arc::clone(&waiting.peer.from);
    let headers = shapes::header_list(headers);
    let mut made = Response::new(Outgoing::Whole(None));
    *made.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
    if shapes::into_map(&headers, made.headers_mut()).is_none() {
        return unsendable(&from);
    }
    let (parts, writer) = writers::for_connection(&from);
    let (work, came) = upgraded::carry(upgrade, parts);
    streams::keep_connection(number, &from, came);
    waiting.peer.running.set(reactor::tokio().spawn(work));
    waiting.send(made);
    Pair {
        value: results::ok_object(shapes::outgoing(writer)),
        status: 0,
    }
}
