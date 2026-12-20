//! The requests of the client, whose answers are read in parts (PRG-16, PRG-19). Each request has
//! a connection of its own: over TLS for `https`, with HTTP/2 if the server chose it during the
//! handshake, and with HTTP/1.1 otherwise.

use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_io::reactor::{self, Waited};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use hyper::body::Incoming;
use hyper::client::conn::{http1, http2};
use hyper::header::{HOST, HeaderValue, SET_COOKIE};
use hyper::rt::{Read, Write};
use hyper::{Method, Request, Response, Uri, Version};
use tokio::net::{TcpStream, lookup_host};
use tokio::sync::oneshot;

use super::executor::Reactor;
use super::target::{Scheme, Target, target};
use super::tls;

use crate::io::Io;
use crate::outgoing::Outgoing;
use crate::problems::{self, HttpProblem};
use crate::shapes::{self, Header};
use crate::streams::{self, Source};
use crate::writers::{self, Client};

/// Connects to the target, trying each of its addresses.
async fn connect(target: &Target) -> Result<TcpStream, HttpProblem> {
    let found = lookup_host((target.host.as_str(), target.port)).await;
    let addresses = found.map_err(|_| problems::name_not_found(&target.host))?;
    let mut last = Err(problems::name_not_found(&target.host));
    for address in addresses {
        match TcpStream::connect(address).await {
            Ok(stream) => return Ok(stream),
            Err(error) => last = Err(problems::of_connecting(&error, address)),
        }
    }
    last
}

/// Sends a request on a connection of its own, over TLS for `https`, and waits for the head of
/// the answer.
async fn exchange(
    target: Target,
    method: Method,
    headers: Vec<Header>,
    body: Outgoing,
) -> Result<Response<Incoming>, HttpProblem> {
    let stream = connect(&target).await?;
    drop(stream.set_nodelay(true));
    let request = request(&target, method, &headers, body)?;
    match target.scheme {
        Scheme::Plain => send_on(Io(stream), request).await,
        Scheme::Tls => {
            let secure = tls::connect(tls::config()?, &target.host, stream).await?;
            if tls::is_http2(&secure) {
                send_on_http2(Io(secure), for_http2(request)?).await
            } else {
                send_on(Io(secure), request).await
            }
        }
    }
}

/// The request that goes to `target`, with the header `Host` unless the program gave one.
fn request(
    target: &Target,
    method: Method,
    headers: &[Header],
    body: Outgoing,
) -> Result<Request<Outgoing>, HttpProblem> {
    let mut request = Request::new(body);
    *request.method_mut() = method;
    *request.uri_mut() = Uri::try_from(&target.path).map_err(|_| HttpProblem::BadUrl)?;
    let unsendable = || HttpProblem::NoAnswer("no answer came (the request is not valid)".into());
    shapes::into_map(headers, request.headers_mut()).ok_or_else(unsendable)?;
    if !request.headers().contains_key(HOST) {
        let host = HeaderValue::from_str(&target.authority).map_err(|_| HttpProblem::BadUrl)?;
        request.headers_mut().insert(HOST, host);
    }
    Ok(request)
}

/// Sends `request` on a connection, and waits for the head of the answer.
async fn send_on<S>(
    connection: S,
    request: Request<Outgoing>,
) -> Result<Response<Incoming>, HttpProblem>
where
    S: Read + Write + Unpin + Send + 'static,
{
    let (mut sender, connection) = http1::handshake(connection)
        .await
        .map_err(|error| problems::of_hyper(&error))?;
    reactor::tokio().spawn(connection);
    let answered = sender.send_request(request).await;
    answered.map_err(|error| problems::of_hyper(&error))
}

/// The request in the form of HTTP/2, which carries the host in the URL instead of the header
/// `Host`. Only `https` speaks HTTP/2 here.
fn for_http2(mut request: Request<Outgoing>) -> Result<Request<Outgoing>, HttpProblem> {
    let host = request.headers_mut().remove(HOST);
    let host = host.as_ref().and_then(|host| host.to_str().ok());
    let path = request
        .uri()
        .path_and_query()
        .map_or("/", |path| path.as_str());
    let absolute = format!("https://{}{path}", host.unwrap_or_default());
    *request.uri_mut() = Uri::try_from(absolute).map_err(|_| HttpProblem::BadUrl)?;
    *request.version_mut() = Version::HTTP_2;
    Ok(request)
}

/// Sends `request` on a connection of HTTP/2, and waits for the head of the answer.
async fn send_on_http2<S>(
    connection: S,
    request: Request<Outgoing>,
) -> Result<Response<Incoming>, HttpProblem>
where
    S: Read + Write + Unpin + Send + 'static,
{
    let (mut sender, connection) = http2::handshake(Reactor, connection)
        .await
        .map_err(|error| problems::of_hyper(&error))?;
    reactor::tokio().spawn(connection);
    let answered = sender.send_request(request).await;
    answered.map_err(|error| problems::of_hyper(&error))
}

/// The target of a URL, with the settings of TLS read before the request waits, if it needs them:
/// reading the root certificates the first time takes a few milliseconds of files.
fn prepared(url: &str) -> Result<Target, HttpProblem> {
    let target = target(url)?;
    match target.scheme {
        Scheme::Plain => Ok(target),
        Scheme::Tls => tls::config().map(|_| target),
    }
}

/// The method of hyper for the name of a `Method`.
fn method(name: &str) -> Method {
    Method::from_bytes(name.as_bytes()).unwrap_or(Method::GET)
}

/// `Http.open(request)`: sends a request, and waits for the status and headers of the answer.
pub fn open(request: u64) -> Pair {
    let request = shapes::request_of(request);
    let url = request.url.clone();
    let target = match prepared(&url) {
        Ok(target) => target,
        Err(problem) => return results::answer(Waited::Done(()), |()| problem.failure(&url)),
    };
    let without = matches!(request.method, "GET" | "HEAD");
    let body = if without {
        Outgoing::Whole(None)
    } else {
        Outgoing::whole(request.body)
    };
    let method = method(request.method);
    let waited = reactor::wait(exchange(target, method, request.headers, body));
    results::answer(waited, |answered| match answered {
        Ok(response) => results::ok_object(stream_of(response, &url)),
        Err(problem) => problem.failure(&url),
    })
}

/// `HttpParts.send(request)`: sends the head of a request, whose body a writer writes.
#[must_use]
pub fn send(request: u64) -> Pair {
    let request = shapes::request_of(request);
    let url = request.url.clone();
    let checked = prepared(&url).and_then(|target| match request.method {
        "GET" | "HEAD" => Err(HttpProblem::NoAnswer(format!(
            "no answer came, because a {} request has no body",
            request.method
        ))),
        _ => Ok(target),
    });
    let target = match checked {
        Ok(target) => target,
        Err(problem) => return results::answer(Waited::Done(()), |()| problem.failure(&url)),
    };
    let (body, keep) = writers::for_client(&url);
    let failure = Arc::new(Mutex::new(None));
    let failed = Arc::clone(&failure);
    let (answer, reply) = oneshot::channel();
    let method = method(request.method);
    let sending = reactor::tokio().spawn(async move {
        let answered = exchange(target, method, request.headers, body).await;
        if let Err(problem) = &answered {
            *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(problem.clone());
        }
        drop(answer.send(answered));
    });
    let number = keep(Client {
        failure,
        reply: Some(reply),
        abort: sending.abort_handle(),
    });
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

/// Keeps the answer as an open stream, and gives back its `Stream`.
pub(crate) fn stream_of(response: Response<Incoming>, url: &str) -> u64 {
    let number = streams::next_number();
    let status = response.status().as_u16();
    let headers = fetched_headers(&response);
    streams::keep(number, url, response.into_body(), Source::Answer);
    shapes::stream(number, status, &headers)
}
