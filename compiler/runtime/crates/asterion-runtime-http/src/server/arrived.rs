//! A request that arrives at a server: the server gives it to the program as soon as its head has
//! come, keeps its body to be read in parts, and waits for the answer of the program.

use std::mem;
use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_objects::objects;
use hyper::body::Incoming;
use hyper::header::{HOST, UPGRADE};
use hyper::upgrade::{self, OnUpgrade};
use hyper::{Method, Request, Response, StatusCode, Version};
use tokio::sync::{mpsc, oneshot};

use super::ending::gone::{Gone, Watch};
use crate::io::upgraded::Running;
use crate::outgoing::{Broken, Outgoing};
use crate::shapes;

/// How long a client may send nothing of a body that the server waits for.
pub(crate) const SILENCE: Duration = Duration::from_secs(10);

/// A body of a request that arrived, which the program reads in parts, with the URL of the request.
pub(crate) struct InParts {
    pub(crate) body: Incoming,
    pub(crate) url: String,
}

/// The other side of a connection of a server.
pub(crate) struct Peer {
    /// Its address.
    pub(crate) from: Arc<str>,
    /// The name in the certificate that it presented and that was checked.
    pub(crate) client: Option<String>,
    /// What runs on the connection after an answer 101.
    pub(crate) running: Running,
}

/// A request that arrived, with the way to answer it.
pub(crate) struct Arrived {
    pub(crate) request: Held,
    pub(crate) in_parts: InParts,
    /// The connection itself, if the request asks to go on in another protocol.
    pub(crate) upgrade: Option<OnUpgrade>,
    pub(crate) peer: Arc<Peer>,
    pub(crate) answer: oneshot::Sender<Response<Outgoing>>,
    pub(crate) gone: Arc<Gone>,
}

/// The `Request` of a request that arrived, which this holds until the program gets it.
pub(crate) struct Held(u64);

impl Held {
    /// Takes the `Request`.
    pub(crate) fn take(mut self) -> u64 {
        mem::take(&mut self.0)
    }
}

impl Drop for Held {
    /// A request that the program did not get, as when its server stopped, lets go of its value.
    fn drop(&mut self) {
        if self.0 != 0 {
            objects::release(self.0);
        }
    }
}

/// What the connections of a server share.
pub(crate) struct Arrival {
    pub(crate) queue: mpsc::UnboundedSender<Arrived>,
}

/// An answer without a body.
fn empty(status: StatusCode) -> Response<Outgoing> {
    let mut response = Response::new(Outgoing::Whole(None));
    *response.status_mut() = status;
    response
}

/// The URL and the headers of a request as the program sees them, the headers as an array of
/// `Header`. A request of HTTP/2 has its host and path in the URL instead of in a header and the
/// request line, so the program gets them as over HTTP/1.1: the path with the query, and the
/// header `host` first.
fn url_and_headers<B>(request: &Request<B>) -> (String, u64) {
    let map = request.headers();
    let uri = request.uri();
    if request.version() != Version::HTTP_2 {
        return (uri.to_string(), shapes::headers_of_map(map, None));
    }
    let host = uri
        .authority()
        .filter(|_| !map.contains_key(HOST))
        .map(|authority| ("host", authority.as_str()));
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    (path.to_owned(), shapes::headers_of_map(map, host))
}

/// Whether an answer with `status` to a request with the method `asked` can have a body.
fn has_body(asked: &Method, status: StatusCode) -> bool {
    *asked != Method::HEAD && status != StatusCode::NO_CONTENT && status != StatusCode::NOT_MODIFIED
}

/// Gives a request to the program, and gives back its answer. A method that `Method` does not have
/// gets 501.
pub(crate) async fn arrived(
    mut request: Request<Incoming>,
    peer: Arc<Peer>,
    arrival: Arc<Arrival>,
) -> Result<Response<Outgoing>, Broken> {
    let Some(method) = shapes::method_tag(request.method().as_str()) else {
        return Ok(empty(StatusCode::NOT_IMPLEMENTED));
    };
    let asked = request.method().clone();
    let asks = request.headers().contains_key(UPGRADE) && request.version() == Version::HTTP_11;
    let upgrade = asks.then(|| upgrade::on(&mut request));
    let (url, headers) = url_and_headers(&request);
    let (answer, answered) = oneshot::channel();
    let gone = Gone::new();
    let arrived = Arrived {
        request: Held(shapes::arrived_request(method, &url, headers)),
        in_parts: InParts {
            body: request.into_body(),
            url,
        },
        upgrade,
        peer,
        answer,
        gone: Arc::clone(&gone),
    };
    arrival.queue.send(arrived).map_err(|_| Broken)?;
    // Dropped by hyper while it waits when the client goes away.
    let watch = Watch::new(gone);
    let response = answered.await;
    // A whole answer is sent now; a body in parts has a watch of its own.
    match &response {
        // hyper drops a body that such an answer cannot have, and the client is still there.
        Ok(response) if response.body().is_in_parts() && has_body(&asked, response.status()) => {
            watch.pass_on();
        }
        Ok(_) | Err(_) => watch.sent(),
    }
    response.map_err(|_| Broken)
}
