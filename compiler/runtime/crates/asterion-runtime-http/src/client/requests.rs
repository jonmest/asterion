//! The requests of the client, whose answers are read in parts (PRG-16, PRG-19). A request has
//! a connection for itself, which later ones use again: over TLS for `https`, with HTTP/2 if the server chose it during the
//! handshake, and with HTTP/1.1 otherwise.

use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::machine::clock::Moment;
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use http_body_util::{BodyExt, Limited};
use hyper::body::{Body, Bytes, Incoming};
use hyper::header::{CONTENT_ENCODING, CONTENT_LENGTH, SET_COOKIE, UPGRADE};
use hyper::upgrade;
use hyper::{Method, Response, StatusCode};
use tokio::sync::{mpsc, oneshot};

#[cfg(feature = "tls")]
use super::connections::making;
use super::connections::opening::{self, Connection, Leaving};
use super::decoding::{self, AnswerBody};
use super::limit::Limit;
use super::pool::{self, Origin, Wanted};
use super::proxies;
use super::redirects::{self, Asked, Sent};
use super::target::{Scheme, Target, target};
use super::tls::{self, Identity};
use crate::io::upgraded::{self, Carried};
use crate::problems::{About, HttpProblem};
use crate::shapes::{self, Call, Header, Trust};
use crate::streams::{self, OfClient};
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
    Err(HttpProblem::Other(format!(
        "it pointed to another address more than {} times",
        redirects::MOST
    )))
}

/// Sends a request on a kept connection to its origin if there is one, else on a new one. A
/// request that a kept connection did not send, that the server says it did not begin, or that can be sent again after
/// the connection broke, goes on a new connection.
async fn send_once(asked: &mut Asked) -> Result<Response<Incoming>, HttpProblem> {
    let origin = Origin::of(&asked.target);
    let mut request = asked.request()?;
    let oldest = if asked.can_repeat() {
        pool::IDLE_TIME
    } else {
        pool::FRESH
    };
    let begun = Moment::now();
    let mut wanted = Wanted {
        oldest,
        since: None,
    };
    // Whether the server may have done what a connection that broke carried to it.
    let mut was_sent = false;
    let mut tries = 0;
    loop {
        let mut connection = match connection(&origin, &asked.target, wanted).await {
            Err(HttpProblem::NotConnected(reason)) if was_sent => {
                let reason = format!("the other side closed it, and then: {reason}");
                return Err(HttpProblem::ConnectionLost(reason));
            }
            found => found?,
        };
        // One that is new did not close because nobody used it.
        let was_kept = connection.made < begun;
        asked.is_sent.store(true, Ordering::SeqCst);
        let unanswered = match connection.send(request).await {
            Ok(response) => return Ok(carried(origin, connection, response)),
            Err(unanswered) => unanswered,
        };
        // Whatever ended this connection may have ended those from before as well.
        wanted.since = Some(Moment::now());
        tries += 1;
        // One that others share can end because of them, also if it is new.
        if (was_kept || connection.is_shared() && tries < TRIES)
            && let Some(unsent) = unanswered.unsent
        {
            request = unsent;
            continue;
        }
        let is_untouched = unanswered.is_untouched;
        asked.is_sent.store(!is_untouched, Ordering::SeqCst);
        let is_lost = matches!(unanswered.problem, HttpProblem::ConnectionLost(_));
        // A server that is just being replaced takes a connection, and then no request on it.
        let goes_again = if is_untouched {
            asked.is_whole() && tries < TRIES
        } else {
            was_kept && is_lost && asked.can_repeat()
        };
        if !goes_again {
            return Err(unanswered.problem);
        }
        was_sent |= !is_untouched;
        request = asked.request()?;
    }
}

/// How many connections a request gets while the server says that it did not begin it.
const TRIES: usize = 3;

/// A kept connection for a request, or a new one.
async fn connection(
    origin: &Origin,
    target: &Target,
    wanted: Wanted,
) -> Result<Connection, HttpProblem> {
    #[cfg(feature = "tls")]
    if target.scheme == Scheme::Tls {
        return making::connection(origin, target, wanted).await;
    }
    match pool::take_ready(origin, wanted).await {
        Some(kept) => Ok(kept),
        None => opening::open(target).await,
    }
}

/// The answer that came on `connection`, with what closes the connection if the program does not read
/// the body to its end. The connection is kept once it did.
fn carried(
    origin: Origin,
    mut connection: Connection,
    mut response: Response<Incoming>,
) -> Response<Incoming> {
    connection.lasts = pool::lasts(response.headers());
    let leaving = pool::keep(origin, connection);
    response.extensions_mut().insert(leaving);
    response
}

/// Sends a request that asks to go on in another protocol, on a connection of its own. After the
/// answer 101, `parts` go to the connection, and what comes from it is in the answer.
async fn go_on(
    mut asked: Asked,
    parts: mpsc::Receiver<Bytes>,
) -> Result<Response<Incoming>, HttpProblem> {
    let request = asked.request()?;
    let mut connection = opening::open(&asked.target).await?;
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
        let is_whole = body.collect().await.is_ok();
        match leaving {
            Some(leaving) if is_whole => leaving.is_read(),
            Some(leaving) => leaving.leave(),
            None => {}
        }
    }));
}

/// Where a call goes, with the settings of TLS read before the request waits, if it needs them: reading the
/// root certificates the first time takes a few milliseconds of files.
fn prepared(call: &Call) -> Result<Target, HttpProblem> {
    let mut target = target(&call.url)?;
    if target.scheme == Scheme::Tls {
        target.identity = tls::identity(&call.trust)?;
        tls::config(target.identity.as_ref()).map(|_| ())?;
    }
    target.proxy = proxies::of(&target, call.proxy.as_deref())?;
    Ok(target)
}

/// The settings of TLS for another server than that of the call, which does not get to see the certificate.
fn elsewhere(call: &Call) -> Result<Option<Identity>, HttpProblem> {
    let trust = Trust {
        keys: None,
        roots: call.trust.roots.clone(),
    };
    if call.trust == Trust::default() {
        return Ok(None);
    }
    tls::identity(&trust)
}

/// The method of hyper for the name of a `Method`.
fn method(name: &str) -> Method {
    Method::from_bytes(name.as_bytes()).unwrap_or(Method::GET)
}

/// Gives back a failure without waiting.
fn fails(problem: &HttpProblem, about: &About) -> Pair {
    results::answer(Waited::Done(()), |()| problem.failure(about))
}

/// `Http.ask(call)`: sends a request, and waits for the status and headers of the answer.
#[must_use]
pub fn ask(call: u64) -> Pair {
    let mut call = shapes::call(call);
    let limit = call.limit;
    let mut about = About::call(&call);
    let prepared = prepared(&call).and_then(|target| Ok((target, elsewhere(&call)?)));
    let (target, elsewhere) = match prepared {
        Ok(prepared) => prepared,
        Err(problem) => return fails(&problem, &about),
    };
    let body = mem::take(&mut call.body);
    let without = matches!(call.method, "GET" | "HEAD") || body.is_empty();
    let is_sent = Arc::new(AtomicBool::new(false));
    let asked = Asked {
        url: call.url,
        target,
        method: method(call.method),
        headers: call.headers,
        body: Sent::Whole((!without).then(|| Bytes::from(body))),
        follows: call.follows_redirects,
        elsewhere,
        proxy: call.proxy,
        is_sent: Arc::clone(&is_sent),
    };
    let of_exchange = about.clone();
    let waited = reactor::wait(Work::Answer, async move {
        limit.of(Box::pin(exchange(asked, of_exchange))).await
    });
    results::answer(waited, |answered| match answered {
        Ok(response) => stream_of(response, about, limit),
        Err(problem) => {
            // Without a connection in time, the server got nothing.
            about.repeatable |= !is_sent.load(Ordering::SeqCst);
            problem.failure(&about)
        }
    })
}

/// `Http.begin_call(call)`: sends the head of a request, whose body a writer writes.
#[must_use]
pub fn begin(call: u64) -> Pair {
    let call = shapes::call(call);
    let limit = call.limit;
    let about = About::call(&call);
    let mut named = call.headers.iter();
    let goes_on = named.any(|header| header.name.eq_ignore_ascii_case(UPGRADE.as_str()));
    let checked = match call.method {
        "GET" | "HEAD" if !goes_on => Err(HttpProblem::Other(format!(
            "a {} request has no body",
            call.method
        ))),
        _ => prepared(&call).and_then(|target| Ok((target, elsewhere(&call)?))),
    };
    let (mut target, elsewhere) = match checked {
        Ok(target) => target,
        Err(problem) => return fails(&problem, &about),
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
        url: call.url,
        target,
        method: method(call.method),
        headers: call.headers,
        body,
        follows: call.follows_redirects,
        elsewhere,
        proxy: call.proxy,
        is_sent: Arc::default(),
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
        limit,
        goes_on,
    };
    let number = writers::keep_client(writer, client, limit.length());
    results::answer(Waited::Done(()), |()| {
        results::ok_object(shapes::outgoing(number))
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

/// Keeps the answer as an open stream, and gives it back, or a failure if the client does
/// not decode so many encodings.
pub(crate) fn stream_of(response: Response<Incoming>, about: About, limit: Limit) -> u64 {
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
    let mut headers = fetched_headers(&response);
    if !encodings.is_empty() && !response.body().is_end_stream() {
        // They are about the body as it was on the way, which nobody has any more.
        let gone = [CONTENT_ENCODING.as_str(), CONTENT_LENGTH.as_str()];
        headers.retain(|header| !gone.contains(&header.name.as_str()));
    }
    let carried = response.extensions().get::<Carried>();
    if let Some(came) = carried.and_then(Carried::take) {
        streams::keep_client_connection(number, about, came);
        return results::ok_object(shapes::incoming(number, status, &headers));
    }
    let of = OfClient {
        leaving: response.extensions().get().cloned(),
        limit,
    };
    let body = AnswerBody::new(response.into_body(), encodings);
    streams::keep_answer(number, about, body, of);
    results::ok_object(shapes::incoming(number, status, &headers))
}
