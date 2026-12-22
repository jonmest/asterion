//! A request that arrives at a server: the server reads its body whole, or keeps it to be read in
//! parts, and gives it to the program, then waits for the answer of the program.

use std::error::Error;
use std::mem;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use asterion_runtime_objects::objects;
use http_body_util::{BodyExt, LengthLimitError, Limited};
use hyper::body::{Body, Bytes, Frame, Incoming, SizeHint};
use hyper::header::{CONTENT_LENGTH, HOST};
use hyper::{Method, Request, Response, StatusCode, Version};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{self, Sleep};

use super::gone::{Gone, Watch};
use crate::outgoing::{Broken, Outgoing};
use crate::shapes;

/// The largest body of a request that a server reads whole. A larger one is answered with 413
/// without reaching the program.
const MOST: usize = 16 * 1024 * 1024;

/// How long a client may send nothing of a body that the server waits for.
pub(crate) const SILENCE: Duration = Duration::from_secs(10);

/// A body that fails when nothing of it came for `SILENCE`.
struct Steady<B> {
    body: B,
    /// Ends when nothing came for too long, while the server waits.
    silence: Option<Pin<Box<Sleep>>>,
}

impl<B> Body for Steady<B>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: Error + Send + Sync + 'static,
{
    type Data = Bytes;
    type Error = Box<dyn Error + Send + Sync>;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        if let Poll::Ready(frame) = Pin::new(&mut self.body).poll_frame(context) {
            // A frame of HTTP/2 without bytes is no progress.
            let empty =
                matches!(&frame, Some(Ok(frame)) if frame.data_ref().is_some_and(Bytes::is_empty));
            if !empty {
                self.silence = None;
            }
            return Poll::Ready(frame.map(|frame| frame.map_err(Into::into)));
        }
        let silence = self
            .silence
            .get_or_insert_with(|| Box::pin(time::sleep(SILENCE)));
        silence
            .as_mut()
            .poll(context)
            .map(|()| Some(Err(Broken.into())))
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

/// How a server gives the bodies of requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bodies {
    /// Read whole before the program gets the request.
    Whole,
    /// Read by the program in parts.
    InParts,
}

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
}

/// A request that arrived, with the way to answer it.
pub(crate) struct Arrived {
    pub(crate) request: Held,
    pub(crate) in_parts: Option<InParts>,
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
    pub(crate) bodies: Bodies,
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
/// gets 501, and a body that is too large 413.
pub(crate) async fn arrived(
    request: Request<Incoming>,
    peer: Arc<Peer>,
    arrival: Arc<Arrival>,
) -> Result<Response<Outgoing>, Broken> {
    let Some(method) = shapes::method_tag(request.method().as_str()) else {
        return Ok(empty(StatusCode::NOT_IMPLEMENTED));
    };
    let asked = request.method().clone();
    let declared = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<usize>().ok());
    if arrival.bodies == Bodies::Whole && declared.is_some_and(|length| length > MOST) {
        return Ok(empty(StatusCode::PAYLOAD_TOO_LARGE));
    }
    let (parts, incoming) = request.into_parts();
    let request = Request::from_parts(parts, ());
    let (whole, in_parts) = match arrival.bodies {
        Bodies::InParts => (Bytes::new(), Some(incoming)),
        Bodies::Whole => {
            let body = Steady {
                body: incoming,
                silence: None,
            };
            match Limited::new(body, MOST).collect().await {
                Ok(collected) => (collected.to_bytes(), None),
                Err(error) if error.is::<LengthLimitError>() => {
                    return Ok(empty(StatusCode::PAYLOAD_TOO_LARGE));
                }
                Err(_) => return Err(Broken),
            }
        }
    };
    // The values of the program are made once the body is whole, so that nothing holds them while
    // it comes.
    let (url, headers) = url_and_headers(&request);
    let (answer, answered) = oneshot::channel();
    let gone = Gone::new();
    let arrived = Arrived {
        request: Held(shapes::arrived_request(method, &url, headers, &whole)),
        in_parts: in_parts.map(|body| InParts { body, url }),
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
