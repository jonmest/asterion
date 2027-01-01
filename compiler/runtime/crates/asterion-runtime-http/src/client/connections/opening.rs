//! Connections of the client to a server: TCP, TLS for `https`, and HTTP/1.1 or HTTP/2 on top, as
//! the server chose during the handshake. A connection carries one request at a time with
//! HTTP/1.1, and many at once with HTTP/2. A start program without the feature `tls` has neither
//! TLS nor HTTP/2.

#[cfg(not(feature = "tls"))]
use std::future::Ready;
use std::future::{self, Future};
use std::io;
#[cfg(feature = "tls")]
use std::os::fd::AsFd;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::task::Poll;
use std::time::Duration;

use asterion_runtime_io::machine::clock::Moment;
use asterion_runtime_io::names::{self, Unknown};
use asterion_runtime_io::reactor::{self, Stop};
use hyper::body::Incoming;
use hyper::client::conn::http1;
#[cfg(feature = "tls")]
use hyper::header::CONNECTION;
use hyper::header::HOST;
use hyper::rt::{Read, Write};
use hyper::{Request, Response, Uri, Version};
#[cfg(feature = "tls")]
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time;
#[cfg(feature = "tls")]
use tokio_rustls::client::TlsStream;

#[cfg(feature = "tls")]
use super::sharing::{self, Shared};
use crate::client::pool::{self, Origin};
use crate::client::proxies;
#[cfg(feature = "tls")]
use crate::client::refusals::Listening;
use crate::client::target::{Scheme, Target};
use crate::client::tls;
use crate::io::{Io, Lasting};
use crate::outgoing::Outgoing;
use crate::problems::{self, HttpProblem};

/// Why the server refused the certificate of the client, once it said so.
pub(in crate::client) type Refusal = Arc<OnceLock<HttpProblem>>;

/// A connection that can send requests.
pub(in crate::client) struct Connection {
    sender: Sender,
    refusal: Refusal,
    pub(in crate::client) made: Moment,
    /// How long it may lie unused, if the server said so.
    pub(in crate::client) lasts: Option<Duration>,
}

/// The connection of an answer whose body the program reads. It is for other requests after its end, and closed if the
/// program stops before, also when the last reference to this goes. With HTTP/1.1, only that tells the server that
/// nobody listens any more: hyper notices it when more of the body comes, which can be never. An answer over HTTP/2
/// gives back its place on the connection, and hyper ends its request alone.
#[derive(Clone)]
pub(crate) struct Leaving(Arc<Mutex<Option<Carrying>>>);

/// A connection that carries an answer.
struct Carrying {
    origin: Origin,
    connection: Option<Connection>,
}

impl Drop for Carrying {
    fn drop(&mut self) {
        if let Some(connection) = &self.connection {
            connection.abort();
        }
    }
}

impl Leaving {
    pub(in crate::client) fn of(origin: Origin, connection: Connection) -> Leaving {
        let connection = Some(connection);
        Leaving(Arc::new(Mutex::new(Some(Carrying { origin, connection }))))
    }

    /// The answer came whole, so the connection is for other requests now. One that requests share is so all the time.
    pub(crate) fn is_read(&self) {
        if let Some(mut carrying) = self.take()
            && let Some(connection) = carrying.connection.take()
            && !connection.is_shared()
        {
            pool::put(carrying.origin.clone(), connection);
        }
    }

    /// The next part of the answer did not come in time.
    pub(crate) fn is_late(&self) {
        let carrying = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(connection) = carrying.as_ref().and_then(|one| one.connection.as_ref()) {
            connection.is_late();
        }
    }

    /// Closes the connection, unless it is for other requests already.
    pub(crate) fn leave(&self) {
        drop(self.take());
    }

    fn take(&self) -> Option<Carrying> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// What takes the requests of a connection.
enum Sender {
    Http1(http1::SendRequest<Outgoing>, Stop),
    #[cfg(feature = "tls")]
    Http2(Shared),
}

/// Why a request was not answered, with the request itself if it was not sent at all, so that it
/// can go on another connection.
pub(in crate::client) struct Unanswered {
    pub(in crate::client) problem: HttpProblem,
    /// The server said that it did not begin the request, so it can be sent again whatever it asks for.
    pub(in crate::client) is_untouched: bool,
    pub(in crate::client) unsent: Option<Request<Outgoing>>,
}

impl Connection {
    fn new(sender: Sender, refusal: Refusal) -> Connection {
        Connection {
            sender,
            refusal,
            made: Moment::now(),
            lasts: None,
        }
    }

    /// Sends `request`, and waits for the head of the answer.
    pub(in crate::client) async fn send(
        &mut self,
        request: Request<Outgoing>,
    ) -> Result<Response<Incoming>, Unanswered> {
        let sent = match &mut self.sender {
            Sender::Http1(sender, _) => sender.try_send_request(request).await,
            #[cfg(feature = "tls")]
            Sender::Http2(shared) => match for_http2(request) {
                Ok(request) => match shared.send(request).await {
                    Ok(response) if sharing::is_too_large(response.headers()) => {
                        return Err(Unanswered {
                            problem: problems::head_too_large(),
                            is_untouched: false,
                            unsent: None,
                        });
                    }
                    sent => sent,
                },
                Err(problem) => {
                    return Err(Unanswered {
                        problem,
                        is_untouched: false,
                        unsent: None,
                    });
                }
            },
        };
        sent.map_err(|mut error| {
            let unsent = error.take_message().map(for_http1);
            let error = error.into_error();
            // A connection that ended before it took the request says no more than that.
            let problem = match self.refusal.get() {
                Some(refusal) => refusal.clone(),
                None => problems::of_hyper(&error),
            };
            Unanswered {
                problem,
                is_untouched: problems::is_untouched(&error),
                unsent,
            }
        })
    }

    /// Whether the connection can take no more requests, now and later.
    pub(in crate::client) fn is_over(&self) -> bool {
        match &self.sender {
            Sender::Http1(sender, _) => sender.is_closed(),
            #[cfg(feature = "tls")]
            Sender::Http2(shared) => shared.is_over(),
        }
    }

    /// Whether requests share the connection: HTTP/2 carries many at once.
    pub(in crate::client) fn is_shared(&self) -> bool {
        match &self.sender {
            Sender::Http1(..) => false,
            #[cfg(feature = "tls")]
            Sender::Http2(_) => true,
        }
    }

    /// Another handle of a connection that requests share, for one request more. `None` if the server allows no more
    /// at once, or if nobody shares it.
    pub(in crate::client) fn for_one_more(&self) -> Option<Connection> {
        match &self.sender {
            Sender::Http1(..) => None,
            #[cfg(feature = "tls")]
            Sender::Http2(shared) => Some(Connection {
                sender: Sender::Http2(shared.for_one_more()?),
                refusal: Arc::clone(&self.refusal),
                made: self.made,
                lasts: None,
            }),
        }
    }

    /// A handle of a connection that requests share, for `for_one_more`.
    pub(in crate::client) fn for_others(&self) -> Option<Connection> {
        match &self.sender {
            Sender::Http1(..) => None,
            #[cfg(feature = "tls")]
            Sender::Http2(shared) => Some(Connection {
                sender: Sender::Http2(shared.for_others()),
                refusal: Arc::clone(&self.refusal),
                made: self.made,
                lasts: None,
            }),
        }
    }

    /// How many requests it carries at once.
    #[cfg(feature = "tls")]
    pub(super) fn carries(&self) -> usize {
        match &self.sender {
            Sender::Http1(..) => 1,
            Sender::Http2(shared) => shared.most(),
        }
    }

    /// Whether `other` is a handle of the same connection, which requests share.
    pub(in crate::client) fn is_same(&self, other: &Connection) -> bool {
        match (&self.sender, &other.sender) {
            #[cfg(feature = "tls")]
            (Sender::Http2(one), Sender::Http2(other)) => one.is_same(other),
            _ => false,
        }
    }

    /// The next part of the answer on it did not come in time. A connection of HTTP/1.1 ends with its answer.
    fn is_late(&self) {
        match &self.sender {
            Sender::Http1(..) => {}
            #[cfg(feature = "tls")]
            Sender::Http2(shared) => shared.is_late(),
        }
    }

    /// Closes the connection in the middle of an answer, if no other request shares it.
    fn abort(&self) {
        match &self.sender {
            Sender::Http1(_, running) => running.stop(),
            #[cfg(feature = "tls")]
            Sender::Http2(_) => {}
        }
    }

    /// Waits until the connection can take the next request, which with HTTP/1.1 is after the
    /// answer to the last one was read to its end. False if the connection closed instead.
    pub(in crate::client) async fn ready(&mut self) -> bool {
        match &mut self.sender {
            Sender::Http1(sender, _) => sender.ready().await.is_ok(),
            #[cfg(feature = "tls")]
            Sender::Http2(shared) => !shared.is_over(),
        }
    }
}

/// Connects to the target: TCP to the first of its addresses that answers, then TLS for `https`,
/// then the handshake of HTTP.
pub(in crate::client) async fn open(target: &Target) -> Result<Connection, HttpProblem> {
    let stream = connect(target).await?;
    match target.scheme {
        Scheme::Plain => {
            let sender = if target.goes_on {
                // This one has to say when a write fails.
                http1_on(Io(stream)).await?
            } else {
                http1_on(Io(Lasting::new(stream))).await?
            };
            let refusal = Arc::new(OnceLock::new());
            Ok(Connection::new(sender, refusal))
        }
        Scheme::Tls => secure(target, stream).await,
    }
}

/// TLS on a connection, and HTTP/2 or HTTP/1.1 on top, as the server chose.
#[cfg(feature = "tls")]
async fn secure(target: &Target, stream: proxies::Stream) -> Result<Connection, HttpProblem> {
    let mut config = tls::config(target.identity.as_ref())?;
    if target.goes_on {
        config = tls::only_http1(&config);
        let secure = tls::connect(config, &target.host, stream).await?;
        let (stream, refusal) = Listening::new(secure);
        let sender = http1_on(Io(stream)).await?;
        return Ok(Connection::new(sender, refusal));
    }
    over_tls(tls::connect(config, &target.host, stream).await?).await
}

/// HTTP/2 or HTTP/1.1 on a TLS connection.
#[cfg(feature = "tls")]
pub(in crate::client) async fn over_tls<S>(secure: TlsStream<S>) -> Result<Connection, HttpProblem>
where
    S: AsyncRead + AsyncWrite + AsFd + Unpin + Send + 'static,
{
    let http2 = tls::is_http2(&secure);
    let (stream, refusal) = Listening::new(secure);
    let sender = if http2 {
        Sender::Http2(sharing::begin(stream).await?)
    } else {
        http1_on(Io(Lasting::new(stream))).await?
    };
    Ok(Connection::new(sender, refusal))
}

/// Without TLS, an `https` URL is not answered. `asterion` gives a program that sends requests the
/// start program with TLS, so this happens only when it is chosen by hand.
#[cfg(not(feature = "tls"))]
fn secure(_: &Target, _: proxies::Stream) -> Ready<Result<Connection, HttpProblem>> {
    future::ready(tls::config(None).map(|never| match never {}))
}

/// Connects to the target, or to the proxy in front of it, which then connects to it if what comes is encrypted.
pub(in crate::client) async fn connect(target: &Target) -> Result<proxies::Stream, HttpProblem> {
    let Some(proxy) = &target.proxy else {
        return reach(&target.host, target.port)
            .await
            .map(proxies::Stream::plain);
    };
    let stream = reach(&proxy.host, proxy.port).await.map_err(|problem| {
        let HttpProblem::NotConnected(reason) = problem else {
            return problem;
        };
        HttpProblem::NotConnected(format!("the proxy cannot be reached: {reason}"))
    })?;
    if target.scheme == Scheme::Tls || target.goes_on {
        proxies::tunnel(stream, proxy, target).await
    } else {
        Ok(proxies::Stream::plain(stream))
    }
}

/// How long one address may take before the next one is tried as well. So a server with an address that nobody can
/// reach from here, as often one of IPv6, is reached as fast as any other one (RFC 8305).
const NEXT_ADDRESS: Duration = Duration::from_millis(250);

/// A connection that is being opened.
type Opening = Pin<Box<dyn Future<Output = io::Result<TcpStream>> + Send>>;

/// The connections that are being opened at the same time.
#[derive(Default)]
struct Trying(Vec<Opening>);

impl Trying {
    /// The next one that is open or failed, or nothing if none is left.
    async fn next(&mut self) -> Option<io::Result<TcpStream>> {
        future::poll_fn(|context| {
            for (place, one) in self.0.iter_mut().enumerate() {
                if let Poll::Ready(opened) = one.as_mut().poll(context) {
                    drop(self.0.swap_remove(place));
                    return Poll::Ready(Some(opened));
                }
            }
            if self.0.is_empty() {
                Poll::Ready(None)
            } else {
                Poll::Pending
            }
        })
        .await
    }
}

/// Connects to the first address of a host that answers.
async fn reach(host: &str, port: u16) -> Result<TcpStream, HttpProblem> {
    let found = names::look_up(host, port).await;
    let mut addresses = found.map_err(problems::of_name)?.into_iter().peekable();
    let mut last = Err(problems::of_name(Unknown::NoSuchName));
    let mut trying = Trying::default();
    let mut has_more = true;
    loop {
        if has_more {
            match addresses.next() {
                Some(address) => {
                    trying.0.push(Box::pin(TcpStream::connect(address)));
                    has_more = addresses.peek().is_some();
                }
                None => has_more = false,
            }
        }
        let connected = if has_more {
            // After this time, the next address is tried as well.
            let connected = time::timeout(NEXT_ADDRESS, trying.next()).await;
            let Ok(connected) = connected else {
                continue;
            };
            connected
        } else {
            trying.next().await
        };
        match connected {
            Some(Ok(stream)) => {
                drop(stream.set_nodelay(true));
                return Ok(stream);
            }
            Some(Err(error)) => last = Err(problems::of_connecting(&error)),
            None if has_more => {}
            None => return last,
        }
    }
}

/// How large the head of an answer may be, including the status line: the default of Node.
pub(super) const MOST_HEADER: usize = 16 * 1024;

/// How many headers an answer may have: about as many as have room in its head.
pub(super) const MOST_HEADERS: usize = 1000;

/// The handshake of HTTP/1.1. The connection runs on the threads of the reactor.
async fn http1_on<S>(stream: S) -> Result<Sender, HttpProblem>
where
    S: Read + Write + Unpin + Send + 'static,
{
    let mut builder = http1::Builder::new();
    builder.max_header_size(MOST_HEADER);
    builder.max_headers(MOST_HEADERS);
    let (sender, connection) = builder
        .handshake(stream)
        .await
        .map_err(|error| problems::of_hyper(&error))?;
    let running = reactor::begin_for(connection.with_upgrades());
    Ok(Sender::Http1(sender, running.stopper()))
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
