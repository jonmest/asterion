//! A request that arrives at a server: the server reads its body whole, or keeps it to be read in
//! parts, and gives it to the program, then waits for the answer of the program.

use std::sync::Arc;

use http_body_util::{BodyExt, LengthLimitError, Limited};
use hyper::body::Incoming;
use hyper::header::{CONTENT_LENGTH, HOST};
use hyper::{Request, Response, StatusCode, Version};
use tokio::sync::{mpsc, oneshot};

use super::gone::{Gone, Watch};
use crate::outgoing::{Broken, Outgoing};
use crate::shapes::{self, Header};

/// The largest body of a request that a server reads whole. A larger one is answered with 413
/// without reaching the program.
const MOST: usize = 16 * 1024 * 1024;

/// How a server gives the bodies of requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bodies {
    /// Read whole before the program gets the request.
    Whole,
    /// Read by the program in parts.
    InParts,
}

/// A body of a request that arrived.
pub(crate) enum Body {
    Whole(Vec<u8>),
    InParts(Incoming),
}

/// A request that arrived, with the way to answer it.
pub(crate) struct Arrived {
    pub(crate) method: u16,
    pub(crate) url: String,
    pub(crate) headers: Vec<Header>,
    pub(crate) from: String,
    pub(crate) body: Body,
    pub(crate) answer: oneshot::Sender<Response<Outgoing>>,
    pub(crate) gone: Arc<Gone>,
}

/// What the connections of a server share.
pub(crate) struct Arrival {
    pub(crate) bodies: Bodies,
    pub(crate) queue: mpsc::UnboundedSender<Arrived>,
}

/// An answer without a body.
fn empty(status: StatusCode) -> Response<Outgoing> {
    let mut response = Response::new(Outgoing::Whole(None));
    *response.status_mut() = status;
    response
}

/// The URL and the headers of a request as the program sees them. A request of HTTP/2 has its
/// host and path in the URL instead of in a header and the request line, so the program gets
/// them as over HTTP/1.1: the path with the query, and the header `host` first.
fn url_and_headers(request: &Request<Incoming>) -> (String, Vec<Header>) {
    let mut headers = shapes::from_map(request.headers());
    let uri = request.uri();
    if request.version() != Version::HTTP_2 {
        return (uri.to_string(), headers);
    }
    if let Some(authority) = uri.authority()
        && !request.headers().contains_key(HOST)
    {
        let host = Header {
            name: "host".to_owned(),
            value: authority.as_str().to_owned(),
        };
        headers.insert(0, host);
    }
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    (path.to_owned(), headers)
}

/// Gives a request to the program, and gives back its answer. A method that `Method` does not have
/// gets 501, and a body that is too large 413.
pub(crate) async fn arrived(
    request: Request<Incoming>,
    from: Arc<str>,
    arrival: Arc<Arrival>,
) -> Result<Response<Outgoing>, Broken> {
    let Some(method) = shapes::method_tag(request.method().as_str()) else {
        return Ok(empty(StatusCode::NOT_IMPLEMENTED));
    };
    let (url, headers) = url_and_headers(&request);
    let declared = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<usize>().ok());
    let incoming = request.into_body();
    let body = match arrival.bodies {
        Bodies::InParts => Body::InParts(incoming),
        Bodies::Whole if declared.is_some_and(|length| length > MOST) => {
            return Ok(empty(StatusCode::PAYLOAD_TOO_LARGE));
        }
        Bodies::Whole => match Limited::new(incoming, MOST).collect().await {
            Ok(collected) => Body::Whole(collected.to_bytes().to_vec()),
            Err(error) if error.is::<LengthLimitError>() => {
                return Ok(empty(StatusCode::PAYLOAD_TOO_LARGE));
            }
            Err(_) => return Err(Broken),
        },
    };
    let (answer, answered) = oneshot::channel();
    let gone = Gone::new();
    let arrived = Arrived {
        method,
        url,
        headers,
        from: from.to_string(),
        body,
        answer,
        gone: Arc::clone(&gone),
    };
    arrival.queue.send(arrived).map_err(|_| Broken)?;
    // Dropped by hyper while it waits when the client goes away.
    let watch = Watch(gone);
    let response = answered.await;
    // A whole answer is sent now; a body in parts watches on in its writer.
    watch.0.sent();
    response.map_err(|_| Broken)
}
