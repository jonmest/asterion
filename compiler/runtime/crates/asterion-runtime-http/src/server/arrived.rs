//! A request that arrives at a server: the server refuses one that two programs could read in two ways, gives any
//! other one to the program as soon as its head has come, keeps its body to be read in parts, and waits for the
//! answer of the program.

use std::future::Future;
use std::mem;
use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_objects::objects;
use asterion_runtime_values::text;
use hyper::body::{Body, Bytes, Incoming};
use hyper::header::{CONNECTION, CONTENT_TYPE, HOST, HeaderValue, TRANSFER_ENCODING, UPGRADE};
use hyper::upgrade::{self, OnUpgrade};
use hyper::{Method, Request, Response, StatusCode, Uri, Version};
use tokio::sync::{mpsc, oneshot};

use super::ending::gone::{Gone, Watch};
use super::lengths;
use super::limits::unread::Unread;
use super::servers::MOST_OF_HEAD;
use crate::io::upgraded::Running;
use crate::outgoing::{Broken, Outgoing};
use crate::shapes;

/// How long a client may send nothing of a body that the server waits for.
pub(crate) const SILENCE: Duration = Duration::from_secs(10);

/// A body of a request that arrived, which the program reads in parts, with the URL of the request for a failure.
pub(crate) struct InParts {
    pub(crate) body: Incoming,
    pub(crate) url: Arc<str>,
}

/// The other side of a connection of a server.
pub(crate) struct Peer {
    /// Its address.
    pub(crate) from: Arc<str>,
    /// The name in the certificate that it presented and that was checked.
    pub(crate) client: Option<String>,
    /// The text of `from`, which every request on the connection shares.
    pub(crate) from_text: u64,
    /// The `Option` of the text of `client`, or 0 without one, which every request shares.
    pub(crate) certificate: u64,
    /// What runs on the connection after an answer 101.
    pub(crate) running: Running,
    /// Whether the body of its last request was read.
    pub(crate) unread: Unread,
}

impl Peer {
    /// The other side of a connection, at `from`, with the name in its certificate if it presented one.
    pub(crate) fn new(from: Arc<str>, client: Option<String>) -> Peer {
        let from_text = text::new(&from);
        let certificate = match &client {
            Some(name) => text::some_object(text::new(name)),
            None => 0,
        };
        Peer {
            from,
            client,
            from_text,
            certificate,
            running: Running::default(),
            unread: Unread::default(),
        }
    }
}

impl Drop for Peer {
    /// Lets go of the texts that all requests shared, if any remains.
    fn drop(&mut self) {
        objects::release(self.from_text);
        if self.client.is_some() {
            objects::release(self.certificate);
        }
    }
}

/// A request that arrived, with the way to answer it.
pub(crate) struct Arrived {
    pub(crate) request: Held,
    /// Its body, if it came with one.
    pub(crate) in_parts: Option<InParts>,
    /// The connection itself, if the request asks to go on in another protocol.
    pub(crate) upgrade: Option<OnUpgrade>,
    pub(crate) peer: Arc<Peer>,
    pub(crate) answer: oneshot::Sender<Response<Outgoing>>,
    pub(crate) gone: Arc<Gone>,
}

/// The URL and the headers of a request that arrived, which this holds until the program gets them.
pub(crate) struct Held(shapes::Came);

impl Held {
    /// Takes the request.
    pub(crate) fn take(mut self) -> shapes::Came {
        let nothing = shapes::Came {
            method: 0,
            url: 0,
            headers: 0,
        };
        mem::replace(&mut self.0, nothing)
    }
}

impl Drop for Held {
    /// A request that the program did not get, as when its server stopped, lets go of its value.
    fn drop(&mut self) {
        for value in [self.0.url, self.0.headers] {
            if value != 0 {
                objects::release(value);
            }
        }
    }
}

/// What the connections of a server share.
pub(crate) struct Arrival {
    pub(crate) queue: mpsc::UnboundedSender<Arrived>,
}

/// The body of a refusal that is the same in every program, as bytes that are not made again.
fn refusal_body(status: StatusCode, reason: &str) -> Option<&'static [u8]> {
    let body: &'static [u8] = match (status, reason) {
        (StatusCode::BAD_REQUEST, "the path does not begin with a slash") => {
            br#"{"title":"Bad Request","status":400,"detail":"the path does not begin with a slash"}"#
        }
        (StatusCode::BAD_REQUEST, "the header host is missing") => {
            br#"{"title":"Bad Request","status":400,"detail":"the header host is missing"}"#
        }
        (StatusCode::BAD_REQUEST, "the header host is there twice") => {
            br#"{"title":"Bad Request","status":400,"detail":"the header host is there twice"}"#
        }
        (StatusCode::BAD_REQUEST, "the header host does not name a server") => {
            br#"{"title":"Bad Request","status":400,"detail":"the header host does not name a server"}"#
        }
        (StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE, "the headers are too large") => {
            br#"{"title":"Request Header Fields Too Large","status":431,"detail":"the headers are too large"}"#
        }
        (StatusCode::NOT_IMPLEMENTED, ONLY_CHUNKED) => {
            br#"{"title":"Not Implemented","status":501,"detail":"only bodies in chunks are known here"}"#
        }
        (StatusCode::NOT_IMPLEMENTED, "there is no such method here") => {
            br#"{"title":"Not Implemented","status":501,"detail":"there is no such method here"}"#
        }
        _ => return None,
    };
    Some(body)
}

/// The answer to a request that never reaches the program.
fn refused(refusal: &Refusal) -> Response<Outgoing> {
    let Refusal { status, reason } = refusal;
    let body = match refusal_body(*status, reason) {
        Some(body) => Outgoing::Whole(Some(Bytes::from_static(body))),
        None => {
            let title = status.canonical_reason().unwrap_or_default();
            let body = format!(
                "{{\"title\":\"{title}\",\"status\":{},\"detail\":\"{reason}\"}}",
                status.as_u16()
            );
            Outgoing::whole(body.into_bytes())
        }
    };
    let mut response = Response::new(body);
    *response.status_mut() = *status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(shapes::PROBLEM));
    if *status == StatusCode::BAD_REQUEST || *reason == ONLY_CHUNKED {
        // Nobody knows what the rest of the connection means.
        headers.insert(CONNECTION, HeaderValue::from_static("close"));
    }
    response
}

/// Why a body in another form than a length or chunks is refused.
const ONLY_CHUNKED: &str = "only bodies in chunks are known here";

/// Why a request never reaches the program.
struct Refusal {
    status: StatusCode,
    reason: &'static str,
}

const fn bad(reason: &'static str) -> Refusal {
    Refusal {
        status: StatusCode::BAD_REQUEST,
        reason,
    }
}

/// How many bytes the head of a request has, as far as the program sees it.
fn size_of<B>(request: &Request<B>) -> usize {
    let headers = request.headers().iter();
    let headers: usize = headers
        .map(|(name, value)| name.as_str().len() + value.len() + ": \r\n".len())
        .sum();
    headers
        + request
            .uri()
            .path_and_query()
            .map_or(0, |path| path.as_str().len())
}

/// What is wrong with the head of a request of HTTP/1 that hyper takes. Another program on the way could read the
/// same bytes as another request, or for another server.
fn wrong<B>(request: &Request<B>) -> Option<Refusal> {
    if request.version() == Version::HTTP_2 {
        return None;
    }
    // hyper reads in large parts, so it takes up to twice as much.
    if size_of(request) > MOST_OF_HEAD {
        return Some(Refusal {
            status: StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
            reason: "the headers are too large",
        });
    }
    let uri = request.uri();
    let is_path = uri.path().starts_with('/');
    let is_star = uri.path() == "*" && request.method() == Method::OPTIONS;
    let is_address = uri.authority().is_some() && uri.scheme().is_none();
    if is_address || !is_path && !is_star {
        return Some(bad("the path does not begin with a slash"));
    }

    let headers = request.headers();
    let mut hosts = headers.get_all(HOST).iter();
    match (hosts.next(), hosts.next()) {
        (None, _) if request.version() == Version::HTTP_11 => {
            return Some(bad("the header host is missing"));
        }
        (Some(_), Some(_)) => return Some(bad("the header host is there twice")),
        (Some(host), None) if !is_host(host.as_bytes()) => {
            return Some(bad("the header host does not name a server"));
        }
        _ => {}
    }

    let mut encodings = headers.get_all(TRANSFER_ENCODING).iter();
    let first = encodings.next()?;
    let is_chunked = first
        .as_bytes()
        .trim_ascii()
        .eq_ignore_ascii_case(b"chunked");
    let is_known = is_chunked && encodings.next().is_none();
    (!is_known).then_some(Refusal {
        status: StatusCode::NOT_IMPLEMENTED,
        reason: ONLY_CHUNKED,
    })
}

/// Whether the header `host` can be the name or the address of a server, with or without a port. It is empty for an
/// address without a server.
fn is_host(host: &[u8]) -> bool {
    host.iter().all(|byte| {
        byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:[]%".contains(byte) || *byte >= 128
    })
}

/// The URL of a request as the program sees it, the path with the query, as a text.
fn path_and_query(uri: &Uri) -> &str {
    uri.path_and_query().map_or("/", |path| path.as_str())
}

/// Whether an answer with `status` can have a body (RFC 9110, 6.4.1 and 15.3.6). That of 101 is the connection.
pub(super) fn status_has_body(status: StatusCode) -> bool {
    !matches!(
        status,
        StatusCode::NO_CONTENT | StatusCode::RESET_CONTENT | StatusCode::NOT_MODIFIED
    )
}

/// A request that the program has or gets, and how its answer comes back.
struct Waiting {
    answered: oneshot::Receiver<Response<Outgoing>>,
    /// Dropped by hyper while it waits when the client goes away.
    watch: Watch,
}

/// Why a request does not wait for an answer of the program.
enum Unasked {
    Refused(Refusal),
    /// The server takes no more.
    Broken,
}

/// Gives a request to the program, and gives back its answer. The program has it before this is waited for: hyper reads
/// on in between, and takes new memory for that as long as anybody still has the head of this request.
pub(crate) fn arrived(
    request: Request<Incoming>,
    peer: Arc<Peer>,
    arrival: &Arrival,
) -> impl Future<Output = Result<Response<Outgoing>, Broken>> + use<> {
    let asked = request.method().clone();
    let handed_on = hand_on(request, peer, arrival);
    async move {
        match handed_on {
            Ok(waiting) => answer(waiting, &asked).await,
            Err(Unasked::Refused(refusal)) => Ok(refused(&refusal)),
            Err(Unasked::Broken) => Err(Broken),
        }
    }
}

/// Gives a request to the program. A method that `Method` does not have gets 501.
fn hand_on(
    mut request: Request<Incoming>,
    peer: Arc<Peer>,
    arrival: &Arrival,
) -> Result<Waiting, Unasked> {
    peer.unread.came(request.body());
    if let Some(refusal) = wrong(&request) {
        return Err(Unasked::Refused(refusal));
    }
    let Some(method) = shapes::method_tag(request.method().as_str()) else {
        return Err(Unasked::Refused(Refusal {
            status: StatusCode::NOT_IMPLEMENTED,
            reason: "there is no such method here",
        }));
    };
    let asks = request.headers().contains_key(UPGRADE) && request.version() == Version::HTTP_11;
    let upgrade = asks.then(|| upgrade::on(&mut request));
    let (mut parts, body) = request.into_parts();
    let url = path_and_query(&parts.uri);
    // A request of HTTP/2 has its host and path in the URL, and one of HTTP/1.1 to a proxy as well,
    // whose header `host` then does not count (RFC 9112, 3.2.2).
    let host = match parts.uri.authority() {
        Some(authority) => {
            parts.headers.remove(HOST);
            Some(("host", authority.as_str()))
        }
        None => None,
    };
    let came = shapes::Came {
        method,
        url: shapes::url_text(url),
        headers: shapes::headers_of_map(&parts.headers, host),
    };
    // Most requests have no body, and nothing is kept for it then.
    let in_parts = (!body.is_end_stream()).then(|| InParts {
        body,
        url: Arc::from(url),
    });
    let (answer, answered) = oneshot::channel();
    let gone = Gone::new();
    let arrived = Arrived {
        request: Held(came),
        in_parts,
        upgrade,
        peer,
        answer,
        gone: Arc::clone(&gone),
    };
    let sent = arrival.queue.send(arrived);
    sent.map_err(|_| Unasked::Broken)?;
    Ok(Waiting {
        answered,
        watch: Watch::new(gone),
    })
}

/// The answer of the program to a request that `asked` for it with this method.
async fn answer(waiting: Waiting, asked: &Method) -> Result<Response<Outgoing>, Broken> {
    let Waiting { answered, watch } = waiting;
    let mut response = answered.await;
    if let Ok(response) = &mut response {
        // hyper leaves the body out with HTTP/1.1 only, and a client of HTTP/2 can refuse the answer for it.
        if !status_has_body(response.status()) {
            *response.body_mut() = Outgoing::Whole(None);
        }
        lengths::keep_right(response, asked);
    }
    // A whole answer is sent now; a body in parts has a watch of its own.
    match &response {
        // hyper drops a body that such an answer cannot have, and the client is still there.
        Ok(response) if response.body().is_in_parts() && *asked != Method::HEAD => {
            watch.pass_on();
        }
        Ok(_) | Err(_) => watch.sent(),
    }
    response.map_err(|_| Broken)
}

#[cfg(test)]
mod tests {
    use hyper::header::{CONNECTION, CONTENT_TYPE};
    use hyper::{Request, StatusCode};

    use super::{ONLY_CHUNKED, Refusal, refused as refusal_response, wrong};
    use crate::outgoing::Outgoing;
    use crate::shapes;

    /// The status for a request with this first line and these headers.
    fn refused(method: &str, uri: &str, headers: &[(&str, &str)]) -> Option<StatusCode> {
        let mut request = Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        wrong(&request.body(()).ok()?).map(|refusal| refusal.status)
    }

    // [PRG-184]
    #[test]
    fn a_request_that_two_programs_could_read_in_two_ways_is_refused() {
        let bad = Some(StatusCode::BAD_REQUEST);
        assert_eq!(refused("GET", "/", &[("host", "a.test:80")]), None);
        assert_eq!(refused("GET", "http://a/x", &[("host", "b")]), None);
        assert_eq!(refused("OPTIONS", "*", &[("host", "a")]), None);
        assert_eq!(refused("GET", "*", &[("host", "a")]), bad);
        assert_eq!(refused("GET", "a", &[("host", "a")]), bad);
        assert_eq!(refused("GET", "/", &[]), bad);
        assert_eq!(refused("GET", "/", &[("host", "a"), ("host", "a")]), bad);
        assert_eq!(refused("GET", "/", &[("host", "a@b")]), bad);
        assert_eq!(refused("GET", "/", &[("host", "a/b")]), bad);
        let large = "x".repeat(65536);
        let too_large = Some(StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE);
        assert_eq!(
            refused("GET", "/", &[("host", "a"), ("x", &large)]),
            too_large
        );
        let encoded = |values: &[&str]| {
            let mut headers = vec![("host", "a")];
            headers.extend(values.iter().map(|value| ("transfer-encoding", *value)));
            refused("POST", "/", &headers)
        };
        assert_eq!(encoded(&["Chunked"]), None);
        assert_eq!(
            encoded(&["gzip, chunked"]),
            Some(StatusCode::NOT_IMPLEMENTED)
        );
        assert_eq!(
            encoded(&["chunked", "chunked"]),
            Some(StatusCode::NOT_IMPLEMENTED)
        );
    }

    // [PRG-18]
    #[test]
    fn refused_requests_answer_with_the_same_bytes_every_time() {
        let cases = [
            (
                StatusCode::BAD_REQUEST,
                "the path does not begin with a slash",
            ),
            (StatusCode::BAD_REQUEST, "the header host is missing"),
            (StatusCode::BAD_REQUEST, "the header host is there twice"),
            (
                StatusCode::BAD_REQUEST,
                "the header host does not name a server",
            ),
            (
                StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
                "the headers are too large",
            ),
            (StatusCode::NOT_IMPLEMENTED, ONLY_CHUNKED),
            (StatusCode::NOT_IMPLEMENTED, "there is no such method here"),
        ];
        for (status, reason) in cases {
            let response = refusal_response(&Refusal { status, reason });
            let title = status.canonical_reason().unwrap_or_default();
            let expected = format!(
                "{{\"title\":\"{title}\",\"status\":{},\"detail\":\"{reason}\"}}",
                status.as_u16()
            );
            let Outgoing::Whole(Some(body)) = response.body() else {
                panic!("a refusal has a body");
            };
            assert_eq!(body.as_ref(), expected.as_bytes());
            assert_eq!(
                response
                    .headers()
                    .get(CONTENT_TYPE)
                    .and_then(|value| value.to_str().ok()),
                Some(shapes::PROBLEM)
            );
            let closes = status == StatusCode::BAD_REQUEST || reason == ONLY_CHUNKED;
            assert_eq!(
                response.headers().contains_key(CONNECTION),
                closes,
                "{status} {reason}"
            );
        }
    }
}
