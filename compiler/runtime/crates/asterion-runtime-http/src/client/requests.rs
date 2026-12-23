//! The requests of the client, whose answers are read in parts (PRG-16, PRG-19). Each request has
//! a connection of its own: over TLS for `https`, with HTTP/2 if the server chose it during the
//! handshake, and with HTTP/1.1 otherwise.

use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use http_body_util::{BodyExt, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{SET_COOKIE, UPGRADE};
use hyper::upgrade;
use hyper::{Method, Response, StatusCode};
use tokio::sync::{mpsc, oneshot};

use super::connections::{self, Connection, Leaving, Unanswered};
use super::decoding::{self, AnswerBody};
use super::pool::{self, Origin};
use super::redirects::{self, Asked, Sent};
use super::target::{Scheme, Target, target};
use super::tls;
use crate::io::upgraded::{self, Carried};
use crate::problems::{About, HttpProblem};
use crate::shapes::{self, Header, TlsKeys};
use crate::streams;
use crate::writers::{self, Client};

/// How much of the body of an answer that points elsewhere is read, so that its connection can be
/// kept. A longer body closes the connection.
const DRAINED: usize = 64 * 1024;

/// A mark on an answer whose request asked for a body without an encoding. If it has one all the
/// same, the program gets it as it came, because that is how the server keeps it.
#[derive(Debug, Clone, Copy)]
struct AsItCame;

/// Sends a request, follows the answers that point elsewhere if it should, and waits for the head
/// of the last answer.
async fn exchange(mut asked: Asked, about: About) -> Result<Response<Incoming>, HttpProblem> {
    let is_plain = asked.wants_no_encoding();
    for step in 0..=redirects::MOST {
        let answered = send_once(&mut asked).await;
        let mut response = if step > 0 && !about.repeatable {
            redirects::after_answer(answered)?
        } else {
            answered?
        };
        if is_plain {
            response.extensions_mut().insert(AsItCame);
        }
        match redirects::next(asked, &response)? {
            Some(next) => {
                drain(response);
                asked = next;
            }
            None => return Ok(response),
        }
    }
    Err(HttpProblem::NoAnswer(
        "no answer came (redirect count exceeded)".into(),
    ))
}

/// Sends a request on a kept connection to its origin if there is one, else on a new one. A
/// request that a kept connection did not send, or that can be sent again after the connection
/// broke, goes on a new connection once.
async fn send_once(asked: &mut Asked) -> Result<Response<Incoming>, HttpProblem> {
    let origin = Origin::of(&asked.target);
    let mut request = asked.request()?;
    if let Some(mut kept) = pool::take(&origin) {
        match kept.send(request).await {
            Ok(response) => return Ok(carried(origin, kept, response)),
            Err(Unanswered {
                unsent: Some(unsent),
                ..
            }) => request = unsent,
            Err(Unanswered { problem, .. }) => {
                if !(asked.can_repeat() && matches!(problem, HttpProblem::Closed(_))) {
                    return Err(problem);
                }
                request = asked.request()?;
            }
        }
    }
    let mut connection = connections::open(&asked.target).await?;
    let answered = connection.send(request).await;
    let response = answered.map_err(|unanswered| unanswered.problem)?;
    Ok(carried(origin, connection, response))
}

/// The answer that came on `connection`, with what closes the connection if the program does not read
/// the body to its end. The connection is kept once it did.
fn carried(
    origin: Origin,
    connection: Connection,
    mut response: Response<Incoming>,
) -> Response<Incoming> {
    let leaving = connection.leaving();
    response.extensions_mut().insert(leaving.clone());
    pool::keep(origin, connection, leaving);
    response
}

/// Sends a request that asks to go on in another protocol, on a connection of its own. After the
/// answer 101, `parts` go to the connection, and what comes from it is in the answer.
async fn go_on(
    mut asked: Asked,
    parts: mpsc::Receiver<Bytes>,
) -> Result<Response<Incoming>, HttpProblem> {
    let request = asked.request()?;
    let mut connection = connections::open(&asked.target).await?;
    let answered = connection.send(request).await;
    let mut response = answered.map_err(|unanswered| unanswered.problem)?;
    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        let (work, came) = upgraded::carry(upgrade::on(&mut response), parts);
        response.extensions_mut().insert(Carried::new(came));
        drop(reactor::tokio().spawn(work));
    }
    Ok(response)
}

/// Reads the body of an answer that points elsewhere to its end on the threads of the reactor, so
/// that its connection can be kept.
fn drain(response: Response<Incoming>) {
    let leaving = response.extensions().get::<Leaving>().cloned();
    let body = Limited::new(response.into_body(), DRAINED);
    drop(reactor::tokio().spawn(async move {
        if body.collect().await.is_err()
            && let Some(leaving) = leaving
        {
            leaving.leave();
        }
    }));
}

/// The target of a URL, with the settings of TLS read before the request waits, if it needs them:
/// reading the root certificates the first time takes a few milliseconds of files.
///
/// With `keys`, the client presents a certificate, if the server asks for one.
fn prepared(url: &str, keys: Option<&TlsKeys>) -> Result<Target, HttpProblem> {
    let mut target = target(url)?;
    match target.scheme {
        Scheme::Plain => Ok(target),
        Scheme::Tls => {
            target.identity = keys.map(tls::identity).transpose()?;
            tls::config(target.identity.as_ref()).map(|_| target)
        }
    }
}

/// The method of hyper for the name of a `Method`.
fn method(name: &str) -> Method {
    Method::from_bytes(name.as_bytes()).unwrap_or(Method::GET)
}

/// `Http.open(request)`: sends a request, and waits for the status and headers of the answer.
#[must_use]
pub fn open(request: u64) -> Pair {
    open_with(request, None)
}

/// `HttpsClient.open(request, keys)`: the same, and presents the certificate in the files `keys`.
#[must_use]
pub fn open_tls(request: u64, keys: u64) -> Pair {
    open_with(request, Some(&shapes::tls_keys(keys)))
}

/// Sends a request, and waits for the status and headers of the answer.
fn open_with(request: u64, keys: Option<&TlsKeys>) -> Pair {
    let request = shapes::request_of(request);
    let about = About::request(&request);
    let target = match prepared(&about.url, keys) {
        Ok(target) => target,
        Err(problem) => return results::answer(Waited::Done(()), |()| problem.failure(&about)),
    };
    let without = matches!(request.method, "GET" | "HEAD") || request.body.is_empty();
    let body = if without {
        None
    } else {
        Some(Bytes::from(request.body))
    };
    let asked = Asked {
        url: about.url.clone(),
        target,
        method: method(request.method),
        headers: request.headers,
        body: Sent::Whole(body),
        follows: request.follows_redirects,
    };
    let waited = reactor::wait(Work::Answer, exchange(asked, about.clone()));
    results::answer(waited, |answered| match answered {
        Ok(response) => stream_of(response, about),
        Err(problem) => problem.failure(&about),
    })
}

/// `HttpParts.send(request)`: sends the head of a request, whose body a writer writes.
#[must_use]
pub fn send(request: u64) -> Pair {
    let request = shapes::request_of(request);
    let about = About::request(&request);
    let mut named = request.headers.iter();
    let goes_on = named.any(|header| header.name.eq_ignore_ascii_case(UPGRADE.as_str()));
    let checked = prepared(&about.url, None).and_then(|target| match request.method {
        "GET" | "HEAD" if !goes_on => Err(HttpProblem::NoAnswer(format!(
            "no answer came, because a {} request has no body",
            request.method
        ))),
        _ => Ok(target),
    });
    let mut target = match checked {
        Ok(target) => target,
        Err(problem) => return results::answer(Waited::Done(()), |()| problem.failure(&about)),
    };
    target.goes_on = goes_on;
    let of_request = about.clone();
    let (body, parts, writer) = if goes_on {
        let (parts, writer) = writers::for_client_connection(about);
        (Sent::Whole(None), Some(parts), writer)
    } else {
        let (body, writer) = writers::for_client(about);
        (Sent::Parts(Some(body)), None, writer)
    };
    let failure = Arc::new(Mutex::new(None));
    let failed = Arc::clone(&failure);
    let (answer, reply) = oneshot::channel();
    let asked = Asked {
        url: of_request.url.clone(),
        target,
        method: method(request.method),
        headers: request.headers,
        body,
        follows: request.follows_redirects,
    };
    let sending = reactor::tokio().spawn(async move {
        let answered = match parts {
            Some(parts) => go_on(asked, parts).await,
            None => exchange(asked, of_request).await,
        };
        if let Err(problem) = &answered {
            *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(problem.clone());
        }
        drop(answer.send(answered));
    });
    let client = Client {
        failure,
        reply: Some(reply),
        abort: sending.abort_handle(),
        goes_on,
    };
    let number = writers::keep_client(writer, client);
    results::answer(Waited::Done(()), |()| {
        results::ok_object(shapes::writer(number))
    })
}

/// The headers of an answer as `fetch` gives them: sorted by name, and the values of a name
/// joined with `, `, except for `set-cookie`.
fn fetched_headers(response: &Response<Incoming>) -> Vec<Header> {
    let mut sorted = shapes::from_map(response.headers());
    sorted.sort_by(|left, right| left.name.cmp(&right.name));
    let mut joined: Vec<Header> = Vec::with_capacity(sorted.len());
    for header in sorted {
        match joined.last_mut() {
            Some(previous)
                if previous.name == header.name && header.name != SET_COOKIE.as_str() =>
            {
                previous.value.push_str(", ");
                previous.value.push_str(&header.value);
            }
            Some(_) | None => joined.push(header),
        }
    }
    joined
}

/// Keeps the answer as an open stream, and gives back its `Stream`, or a failure if the client does
/// not decode so many encodings.
pub(crate) fn stream_of(response: Response<Incoming>, about: About) -> u64 {
    let encodings = if response.extensions().get::<AsItCame>().is_some() {
        Vec::new()
    } else {
        match decoding::encodings_of(&response) {
            Ok(encodings) => encodings,
            Err(problem) => return problem.failure(&about),
        }
    };
    let number = handles::number(Handle::Stream);
    let status = response.status().as_u16();
    let headers = fetched_headers(&response);
    let carried = response.extensions().get::<Carried>();
    if let Some(came) = carried.and_then(Carried::take) {
        streams::keep_client_connection(number, about, came);
        return results::ok_object(shapes::stream(number, status, &headers));
    }
    let leaving = response.extensions().get().cloned();
    let body = AnswerBody::new(response.into_body(), encodings);
    streams::keep_answer(number, about, body, leaving);
    results::ok_object(shapes::stream(number, status, &headers))
}
