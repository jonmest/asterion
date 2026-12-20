//! The client: requests to web servers over HTTP/1.1, whose answers are read in parts (PRG-19).
//! Each request has a connection of its own. `https` is not on the native target yet.

use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_io::reactor::{self, Waited};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use hyper::body::Incoming;
use hyper::client::conn::http1;
use hyper::header::{HOST, HeaderValue, SET_COOKIE};
use hyper::{Method, Request, Response, Uri};
use tokio::net::{TcpStream, lookup_host};
use tokio::sync::oneshot;

use super::io::Io;
use super::outgoing::Outgoing;
use super::problems::{self, HttpProblem};
use super::shapes::{self, Header};
use super::streams::{self, Source};
use super::writers::{self, Client};

/// The ports that `fetch` refuses to send requests to, from the standard of `fetch`.
const BAD_PORTS: [u16; 82] = [
    1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102,
    103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465,
    512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993,
    995, 1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668,
    6669, 6679, 6697, 10080,
];

/// Where a request goes.
struct Target {
    host: String,
    port: u16,
    /// The host and port, as the header `Host` gives them.
    authority: String,
    /// The path and the query.
    path: String,
}

/// The target of a URL with `http`. A URL that cannot be read is `BadUrl`, as one without a
/// scheme is outside of a browser.
fn target(url: &str) -> Result<Target, HttpProblem> {
    let parsed = Uri::try_from(url).map_err(|_| HttpProblem::BadUrl)?;
    match parsed.scheme_str() {
        Some("http") => {}
        Some("https") => {
            let message = "no answer came, because `https` is not on the native target yet";
            return Err(HttpProblem::NoAnswer(message.to_owned()));
        }
        Some(_) | None => return Err(HttpProblem::BadUrl),
    }
    let authority = parsed.authority().ok_or(HttpProblem::BadUrl)?;
    let port = authority.port_u16().unwrap_or(80);
    if BAD_PORTS.contains(&port) {
        return Err(HttpProblem::NoAnswer(
            "no answer came (bad port)".to_owned(),
        ));
    }
    let host = authority.host();
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    Ok(Target {
        host: host.to_owned(),
        port,
        authority: authority.as_str().to_owned(),
        path: parsed
            .path_and_query()
            .map_or("/", |path| path.as_str())
            .to_owned(),
    })
}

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

/// Sends a request on a connection of its own, and waits for the head of the answer.
async fn exchange(
    target: Target,
    method: Method,
    headers: Vec<Header>,
    body: Outgoing,
) -> Result<Response<Incoming>, HttpProblem> {
    let stream = connect(&target).await?;
    drop(stream.set_nodelay(true));
    let (mut sender, connection) = http1::handshake(Io(stream))
        .await
        .map_err(|error| problems::of_hyper(&error))?;
    reactor::tokio().spawn(connection);
    let mut request = Request::new(body);
    *request.method_mut() = method;
    *request.uri_mut() = Uri::try_from(target.path).map_err(|_| HttpProblem::BadUrl)?;
    let unsendable = || HttpProblem::NoAnswer("no answer came (the request is not valid)".into());
    shapes::into_map(&headers, request.headers_mut()).ok_or_else(unsendable)?;
    if !request.headers().contains_key(HOST) {
        let host = HeaderValue::from_str(&target.authority).map_err(|_| HttpProblem::BadUrl)?;
        request.headers_mut().insert(HOST, host);
    }
    let answered = sender.send_request(request).await;
    answered.map_err(|error| problems::of_hyper(&error))
}

/// The method of hyper for the name of a `Method`.
fn method(name: &str) -> Method {
    Method::from_bytes(name.as_bytes()).unwrap_or(Method::GET)
}

/// `Http.open(request)`: sends a request, and waits for the status and headers of the answer.
pub(crate) fn open(request: u64) -> Pair {
    let request = shapes::request_of(request);
    let url = request.url.clone();
    let target = match target(&url) {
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
pub(crate) fn send(request: u64) -> Pair {
    let request = shapes::request_of(request);
    let url = request.url.clone();
    let checked = target(&url).and_then(|target| match request.method {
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
pub(super) fn stream_of(response: Response<Incoming>, url: &str) -> u64 {
    let number = streams::next_number();
    let status = response.status().as_u16();
    let headers = fetched_headers(&response);
    streams::keep(number, url, response.into_body(), Source::Answer);
    shapes::stream(number, status, &headers)
}

#[cfg(test)]
mod tests {
    use super::target;
    use crate::system::http::problems::HttpProblem;

    #[test]
    fn urls_give_their_target() {
        let found = target("http://[::1]:8080/a?b=1").ok();
        let found = found.map(|found| (found.host, found.port, found.authority, found.path));
        let expected = (
            "::1".to_owned(),
            8080,
            "[::1]:8080".to_owned(),
            "/a?b=1".to_owned(),
        );
        assert_eq!(found, Some(expected));
        assert!(matches!(target("/notes"), Err(HttpProblem::BadUrl)));
        assert!(matches!(target("ftp://a/"), Err(HttpProblem::BadUrl)));
    }
}
