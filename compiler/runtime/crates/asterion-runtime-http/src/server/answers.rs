//! The answers of a server: whole, or a status and headers whose body follows in parts.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_io::handles::{self, Handle, HasHandle};
use asterion_runtime_io::{reactor, results};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{arrays, bytes};
use hyper::upgrade::OnUpgrade;
use hyper::{Response, StatusCode};
use tokio::sync::oneshot;

use super::arrived::Peer;
use super::ending::finishing;
use super::ending::gone::Gone;
use crate::io::upgraded;
use crate::outgoing::Outgoing;
use crate::problems::{About, HttpProblem};
use crate::shapes;
use crate::streams::RequestBody;
use crate::writers;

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

/// A request that the program has, in the `Held` of its `Arrival`.
pub(crate) struct Asked {
    /// What takes its answer, until one was given.
    waiting: Mutex<Option<Waiting>>,
    pub(crate) body: RequestBody,
}

impl HasHandle for Asked {
    const HANDLE: Handle = Handle::Asked;
    const FIELD: u32 = 5;
}

impl Asked {
    pub(crate) fn new(waiting: Waiting, body: RequestBody) -> Asked {
        Asked {
            waiting: Mutex::new(Some(waiting)),
            body,
        }
    }

    fn waiting(&self) -> MutexGuard<'_, Option<Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What watches whether its client went away, if it waits for an answer.
    pub(crate) fn watch(&self) -> Option<Arc<Gone>> {
        let waiting = self.waiting();
        waiting.as_ref().map(|waiting| Arc::clone(&waiting.gone))
    }

    /// Whether it still waits for its answer.
    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting().is_some()
    }

    /// Cuts off its client if it waits: hyper closes the connection, and an answer that still comes goes nowhere.
    pub(crate) fn cut_off(&self) {
        if let Some(waiting) = self.waiting().as_mut() {
            waiting.answer = None;
        }
    }

    /// Ends the wait for an answer: the request function stopped without one, so none comes. Hyper then closes the
    /// connection, if its client is still there.
    pub(crate) fn forget(&self) {
        let forgotten = self.waiting().take();
        drop(forgotten);
    }
}

/// Lets go of the request of a `Held`, when the last reference to that went.
pub(crate) fn unused(held: u64) {
    if let Some(asked) = handles::take_back::<Asked>(held) {
        asked.forget();
        asked.body.end();
    }
}

/// The message of the panic for a second answer to a request.
const ANSWERED: &str = "the request was already answered";

/// The request of an `Arrival` with what takes its answer, if it was not answered.
fn take(arrival: u64) -> Option<(Arc<Asked>, Waiting)> {
    let asked = handles::find::<Asked>(arrival)?;
    let waiting = asked.waiting().take()?;
    Some((asked, waiting))
}

/// A response of hyper, if its status and the array of `Header` can be sent.
fn response_of(status: u64, headers: u64, body: Outgoing) -> Option<Response<Outgoing>> {
    let mut response = with_status(status, body)?;
    shapes::into_map_of(headers, response.headers_mut())?;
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
    let mut made = with_status(objects::field(response, 0), Outgoing::Whole(None))?;
    shapes::into_map_of(objects::field(response, 1), made.headers_mut())?;
    if super::arrived::status_has_body(made.status()) {
        let body = objects::field(response, 2);
        if arrays::length(body) != 0 {
            *made.body_mut() = Outgoing::whole(bytes::to_vec(body));
        }
    }
    Some(made)
}

/// The same for a request that goes on to wait for an answer.
fn unsent(asked: &Asked, waiting: Waiting) -> Pair {
    let from = Arc::clone(&waiting.peer.from);
    *asked.waiting() = Some(waiting);
    unsendable(&from)
}

/// The failure of an answer whose status or headers cannot be sent.
fn unsendable(from: &Arc<str>) -> Pair {
    let problem = HttpProblem::Other("the answer could not be sent".to_owned());
    Pair {
        value: problem.failure_shared(from),
        status: 0,
    }
}

/// `HttpServer.send_answer(arrival, response)`. A client that went away gets nothing, and that is no
/// failure. After an answer that cannot be sent, the request still waits for one that can.
#[must_use]
pub fn answer(arrival: u64, response: u64) -> Pair {
    let Some((asked, waiting)) = take(arrival) else {
        return failure::raised(ANSWERED);
    };
    let Some(made) = whole_response(response) else {
        return unsent(&asked, waiting);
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
    let Some((asked, mut waiting)) = take(arrival) else {
        return failure::raised(ANSWERED);
    };
    if status == GOES_ON {
        let number = objects::field(arrival, 0);
        finishing::begins(number, &waiting.gone);
        return match waiting.upgrade.take() {
            Some(upgrade) => go_on(&asked, waiting, upgrade, headers),
            None => unsendable(&waiting.peer.from),
        };
    }
    if finishing::is_endless(status, headers) {
        finishing::begins(objects::field(arrival, 0), &waiting.gone);
    }
    let Some(mut made) = response_of(status, headers, Outgoing::Whole(None)) else {
        return unsent(&asked, waiting);
    };
    let (body, writer) = writers::for_server(&waiting.peer.from, &waiting.gone);
    *made.body_mut() = body;
    waiting.send(made);
    Pair {
        value: results::ok_object(writers::keep(writer)),
        status: 0,
    }
}

/// Sends the answer 101 to a request, and gives the connection to the program.
fn go_on(asked: &Asked, waiting: Waiting, upgrade: OnUpgrade, headers: u64) -> Pair {
    let from = Arc::clone(&waiting.peer.from);
    let mut made = Response::new(Outgoing::Whole(None));
    *made.status_mut() = StatusCode::SWITCHING_PROTOCOLS;
    if shapes::into_map_of(headers, made.headers_mut()).is_none() {
        return unsendable(&from);
    }
    let (parts, writer) = writers::for_connection(About::shared(Arc::clone(&from)));
    let (work, came) = upgraded::carry(upgrade, parts);
    asked.body.goes_on(from, came);
    waiting.peer.running.set(reactor::begin_for(work));
    waiting.send(made);
    Pair {
        value: results::ok_object(writers::keep(writer)),
        status: 0,
    }
}
