//! Connections of the client to a server: TCP, TLS for `https`, and HTTP/1.1 or HTTP/2 on top, as
//! the server chose during the handshake. A connection carries one request at a time with
//! HTTP/1.1, and many at once with HTTP/2. A start program without the feature `tls` has neither
//! TLS nor HTTP/2.

#[cfg(not(feature = "tls"))]
use std::future::{self, Ready};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use asterion_runtime_io::reactor;
use hyper::body::Incoming;
use hyper::client::conn::http1;
#[cfg(feature = "tls")]
use hyper::client::conn::http2;
#[cfg(feature = "tls")]
use hyper::header::CONNECTION;
use hyper::header::HOST;
use hyper::rt::{Read, Write};
use hyper::{Request, Response, Uri, Version};
use tokio::net::{TcpStream, lookup_host};
use tokio::task::AbortHandle;
#[cfg(feature = "tls")]
use tokio_rustls::client::TlsStream;

#[cfg(feature = "tls")]
use super::refusals::Listening;
use super::target::{Scheme, Target};
use super::tls;
#[cfg(feature = "tls")]
use crate::executor::Reactor;
use crate::io::Io;
use crate::outgoing::Outgoing;
use crate::problems::{self, HttpProblem};

/// Why the server refused the certificate of the client, once it said so.
pub(super) type Refusal = Arc<OnceLock<HttpProblem>>;

/// A connection that can send requests.
pub(super) struct Connection {
    sender: Sender,
    refusal: Refusal,
}

/// Closes the connection of an answer whose body the program stops reading. With HTTP/1.1, only that
/// tells the server that nobody listens any more: hyper notices it when more of the body comes, which
/// can be never. An answer over HTTP/2 needs nothing, because hyper ends its request alone.
#[derive(Clone)]
pub(crate) struct Leaving(Arc<Mutex<Option<AbortHandle>>>);

impl Leaving {
    /// Closes the connection, unless its answer came whole.
    pub(crate) fn leave(&self) {
        if let Some(running) = self.take() {
            running.abort();
        }
    }

    /// The answer came whole, so the connection is for other requests now.
    pub(super) fn is_done(&self) {
        drop(self.take());
    }

    fn take(&self) -> Option<AbortHandle> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// What takes the requests of a connection.
enum Sender {
    Http1(http1::SendRequest<Outgoing>, AbortHandle),
    #[cfg(feature = "tls")]
    Http2(http2::SendRequest<Outgoing>),
}

/// Why a request was not answered, with the request itself if it was not sent at all, so that it
/// can go on another connection.
pub(super) struct Unanswered {
    pub(super) problem: HttpProblem,
    pub(super) unsent: Option<Request<Outgoing>>,
}

impl Connection {
    /// Sends `request`, and waits for the head of the answer.
    pub(super) async fn send(
        &mut self,
        request: Request<Outgoing>,
    ) -> Result<Response<Incoming>, Unanswered> {
        let sent = match &mut self.sender {
            Sender::Http1(sender, _) => sender.try_send_request(request).await,
            #[cfg(feature = "tls")]
            Sender::Http2(sender) => match for_http2(request) {
                Ok(request) => sender.try_send_request(request).await,
                Err(problem) => {
                    let unsent = None;
                    return Err(Unanswered { problem, unsent });
                }
            },
        };
        sent.map_err(|mut error| {
            let unsent = error.take_message().map(for_http1);
            // A connection that ended before it took the request says no more than that.
            let problem = match self.refusal.get() {
                Some(refusal) => refusal.clone(),
                None => problems::of_hyper(&error.into_error()),
            };
            Unanswered { problem, unsent }
        })
    }

    /// Whether the connection can take no more requests.
    pub(super) fn is_closed(&self) -> bool {
        match &self.sender {
            Sender::Http1(sender, _) => sender.is_closed(),
            #[cfg(feature = "tls")]
            Sender::Http2(sender) => sender.is_closed(),
        }
    }

    /// Another handle of the connection, if requests share it: HTTP/2 carries many at once.
    pub(super) fn shared(&self) -> Option<Connection> {
        match &self.sender {
            Sender::Http1(..) => None,
            #[cfg(feature = "tls")]
            Sender::Http2(sender) => Some(Connection {
                sender: Sender::Http2(sender.clone()),
                refusal: Arc::clone(&self.refusal),
            }),
        }
    }

    /// What closes the connection while it carries an answer, if no other request shares it.
    pub(super) fn leaving(&self) -> Leaving {
        let running = match &self.sender {
            Sender::Http1(_, running) => Some(running.clone()),
            #[cfg(feature = "tls")]
            Sender::Http2(_) => None,
        };
        Leaving(Arc::new(Mutex::new(running)))
    }

    /// Waits until the connection can take the next request, which with HTTP/1.1 is after the
    /// answer to the last one was read to its end. False if the connection closed instead.
    pub(super) async fn ready(&mut self) -> bool {
        match &mut self.sender {
            Sender::Http1(sender, _) => sender.ready().await.is_ok(),
            #[cfg(feature = "tls")]
            Sender::Http2(sender) => sender.ready().await.is_ok(),
        }
    }
}

/// Connects to the target: TCP to the first of its addresses that answers, then TLS for `https`,
/// then the handshake of HTTP.
pub(super) async fn open(target: &Target) -> Result<Connection, HttpProblem> {
    let stream = connect(target).await?;
    drop(stream.set_nodelay(true));
    match target.scheme {
        Scheme::Plain => {
            let sender = http1_on(Io(stream)).await?;
            let refusal = Arc::new(OnceLock::new());
            Ok(Connection { sender, refusal })
        }
        Scheme::Tls => secure(target, stream).await,
    }
}

/// TLS on a connection, and HTTP/2 or HTTP/1.1 on top, as the server chose.
#[cfg(feature = "tls")]
async fn secure(target: &Target, stream: TcpStream) -> Result<Connection, HttpProblem> {
    let mut config = tls::config(target.identity.as_ref())?;
    if target.goes_on {
        config = tls::only_http1(&config);
    }
    over_tls(tls::connect(config, &target.host, stream).await?).await
}

/// HTTP/2 or HTTP/1.1 on a TLS connection.
#[cfg(feature = "tls")]
pub(super) async fn over_tls(secure: TlsStream<TcpStream>) -> Result<Connection, HttpProblem> {
    let http2 = tls::is_http2(&secure);
    let (stream, refusal) = Listening::new(secure);
    let sender = if http2 {
        http2_on(Io(stream)).await?
    } else {
        http1_on(Io(stream)).await?
    };
    Ok(Connection { sender, refusal })
}

/// Without TLS, an `https` URL is not answered. `asterion` gives a program that sends requests the
/// start program with TLS, so this happens only when it is chosen by hand.
#[cfg(not(feature = "tls"))]
fn secure(_: &Target, _: TcpStream) -> Ready<Result<Connection, HttpProblem>> {
    future::ready(tls::config(None).map(|never| match never {}))
}

/// Connects to the target, trying each of its addresses.
pub(super) async fn connect(target: &Target) -> Result<TcpStream, HttpProblem> {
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

/// How large the head of an answer may be, including the status line: the default of Node.
const MOST_HEADER: usize = 16 * 1024;

/// The handshake of HTTP/1.1. The connection runs on the threads of the reactor.
async fn http1_on<S>(stream: S) -> Result<Sender, HttpProblem>
where
    S: Read + Write + Unpin + Send + 'static,
{
    let mut builder = http1::Builder::new();
    builder.max_header_size(MOST_HEADER);
    let (sender, connection) = builder
        .handshake(stream)
        .await
        .map_err(|error| problems::of_hyper(&error))?;
    let running = reactor::tokio().spawn(connection.with_upgrades());
    Ok(Sender::Http1(sender, running.abort_handle()))
}

/// The handshake of HTTP/2. The connection runs on the threads of the reactor.
#[cfg(feature = "tls")]
async fn http2_on<S>(stream: S) -> Result<Sender, HttpProblem>
where
    S: Read + Write + Unpin + Send + 'static,
{
    let (sender, connection) = http2::handshake(Reactor, stream)
        .await
        .map_err(|error| problems::of_hyper(&error))?;
    drop(reactor::tokio().spawn(connection));
    Ok(Sender::Http2(sender))
}

/// The request in the form of HTTP/2, which carries the host in the URL instead of the header
/// `Host`. Only `https` speaks HTTP/2 here.
#[cfg(feature = "tls")]
fn for_http2(mut request: Request<Outgoing>) -> Result<Request<Outgoing>, HttpProblem> {
    let host = request.headers_mut().remove(HOST);
    request.headers_mut().remove(CONNECTION);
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

/// A request that was not sent on HTTP/2, back in the form of HTTP/1.1, so that it can go on any
/// connection.
fn for_http1(mut request: Request<Outgoing>) -> Request<Outgoing> {
    if request.version() != Version::HTTP_2 {
        return request;
    }
    if let Some(authority) = request.uri().authority()
        && let Ok(host) = authority.as_str().parse()
    {
        request.headers_mut().insert(HOST, host);
    }
    let path = request.uri().path_and_query().cloned();
    if let Some(path) = path {
        *request.uri_mut() = Uri::from(path);
    }
    *request.version_mut() = Version::HTTP_11;
    request
}
