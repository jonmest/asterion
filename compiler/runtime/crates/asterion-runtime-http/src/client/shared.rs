//! What gRPC has in common with web servers and the client: addresses, connections with TLS or
//! without it, what the calls on a connection have together, and headers. So keys, root certificates, and names of
//! clients work the same for both.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use asterion_runtime_io::notices::Notices;
use hyper::HeaderMap;
use hyper::header::{HeaderName, HeaderValue};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::{client, server};

use super::connections::opening;
pub use super::connections::together::{Heard, Ride, Together};
use super::proxies;
use super::target::{self, Scheme, Target};
use super::tls::{self, Identity};
use crate::problems::HttpProblem;
use crate::server::secure::{self, Keys};
use crate::shapes::{self, Trust};

/// Why an address, a server, or keys cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem(HttpProblem);

impl Display for Problem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.message())
    }
}

/// The server that a client connects to, and the certificate that it presents there.
pub struct Address(Target);

impl Address {
    /// Reads a URL such as `https://shop.example.com:443`. `keys` is a `Tls` of the program, and
    /// `roots` the path of the roots that it trusts, in place of those of the system.
    ///
    /// # Errors
    ///
    /// Says why if the URL or a file cannot be used.
    pub fn read(url: &str, keys: Option<u64>, roots: Option<String>) -> Result<Address, Problem> {
        let mut target = target::target(url).map_err(|problem| {
            if matches!(problem, HttpProblem::Other(_)) {
                return Problem(problem);
            }
            // Someone may have written a password into it, which no message shows.
            let text = if url.contains('@') {
                "the URL of a gRPC server cannot contain a user or a password".to_owned()
            } else {
                format!("`{url}` is not a URL such as `https://example.com:443`")
            };
            Problem(HttpProblem::Other(text))
        })?;
        if target.path != "/" || url.contains('#') {
            let text = format!(
                "the URL of a gRPC server cannot have a path, so leave out what comes after the \
                 port: `{url}`"
            );
            return Err(Problem(HttpProblem::Other(text)));
        }
        let trust = Trust {
            keys: keys.map(shapes::tls_keys),
            roots,
        };
        target.identity = tls::identity(&trust).map_err(Problem)?;
        target.proxy = proxies::of(&target, None).map_err(Problem)?;
        // A connection of gRPC goes on through a proxy as one that is encrypted does.
        target.goes_on = true;
        Ok(Address(target))
    }

    /// What connections can be shared for: the server, and the certificate of the client.
    #[must_use]
    pub fn origin(&self) -> String {
        let identity = self.0.identity.as_ref().map_or(0, Identity::number);
        let scheme = match self.0.scheme {
            Scheme::Plain => "http",
            Scheme::Tls => "https",
        };
        format!("{scheme}://{}#{identity}", self.0.authority)
    }

    /// The URL of a path at the server.
    #[must_use]
    pub fn url(&self, path: &str) -> String {
        let scheme = match self.0.scheme {
            Scheme::Plain => "http",
            Scheme::Tls => "https",
        };
        format!("{scheme}://{}{path}", self.0.authority)
    }

    /// Connects to the server.
    ///
    /// # Errors
    ///
    /// Says why if the server cannot be reached, or its certificate is not accepted.
    pub async fn connect(&self) -> Result<Connection, Problem> {
        let stream = opening::connect(&self.0).await.map_err(Problem)?;
        if self.0.scheme == Scheme::Plain {
            return Ok(Connection(ConnectionKind::Plain(stream)));
        }
        let config = tls::config(self.0.identity.as_ref()).map_err(Problem)?;
        let secure = tls::connect(config, &self.0.host, stream)
            .await
            .map_err(Problem)?;
        if tls::is_http2(&secure) {
            Ok(Connection(ConnectionKind::ToServer(Box::new(secure))))
        } else {
            let text = "the server does not speak HTTP/2".to_owned();
            Err(Problem(HttpProblem::Other(text)))
        }
    }
}

/// A connection with TLS or without it.
pub struct Connection(ConnectionKind);

/// How a connection was made.
enum ConnectionKind {
    /// Without TLS.
    Plain(proxies::Stream),
    /// One of the client.
    ToServer(Box<client::TlsStream<proxies::Stream>>),
    /// One of a server.
    ToClient(Box<server::TlsStream<TcpStream>>),
}

impl Connection {
    /// A connection without TLS, from an accepted or connected TCP stream.
    #[must_use]
    pub fn from_tcp(stream: TcpStream) -> Connection {
        Connection(ConnectionKind::Plain(proxies::Stream::plain(stream)))
    }

    /// The connection of TCP below.
    #[must_use]
    pub fn tcp(&self) -> &TcpStream {
        match &self.0 {
            ConnectionKind::Plain(stream) => stream.tcp(),
            ConnectionKind::ToServer(stream) => stream.get_ref().0.tcp(),
            ConnectionKind::ToClient(stream) => stream.get_ref().0,
        }
    }
}

impl AsyncRead for Connection {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match &mut self.get_mut().0 {
            ConnectionKind::Plain(stream) => Pin::new(stream).poll_read(context, buffer),
            ConnectionKind::ToServer(stream) => Pin::new(stream).poll_read(context, buffer),
            ConnectionKind::ToClient(stream) => Pin::new(stream).poll_read(context, buffer),
        }
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        match &mut self.get_mut().0 {
            ConnectionKind::Plain(stream) => Pin::new(stream).poll_write(context, bytes),
            ConnectionKind::ToServer(stream) => Pin::new(stream).poll_write(context, bytes),
            ConnectionKind::ToClient(stream) => Pin::new(stream).poll_write(context, bytes),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        match &mut self.get_mut().0 {
            ConnectionKind::Plain(stream) => Pin::new(stream).poll_flush(context),
            ConnectionKind::ToServer(stream) => Pin::new(stream).poll_flush(context),
            ConnectionKind::ToClient(stream) => Pin::new(stream).poll_flush(context),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        match &mut self.get_mut().0 {
            ConnectionKind::Plain(stream) => Pin::new(stream).poll_shutdown(context),
            ConnectionKind::ToServer(stream) => Pin::new(stream).poll_shutdown(context),
            ConnectionKind::ToClient(stream) => Pin::new(stream).poll_shutdown(context),
        }
    }
}

/// The keys of a server, whose files it looks at again while it runs.
#[derive(Clone)]
pub struct ServerKeys(Arc<Keys>);

impl ServerKeys {
    /// Reads the files that the settings of a server of gRPC name: its `Tls`, and its
    /// `ClientCertificates`.
    ///
    /// # Errors
    ///
    /// Says why if they cannot be used.
    pub fn read(tls: u64, clients: u64, notices: &Arc<Notices>) -> Result<ServerKeys, Problem> {
        let keys = secure::keys(&shapes::tls(tls, clients), notices).map_err(Problem)?;
        Ok(ServerKeys(Arc::new(keys)))
    }

    /// The handshake of a connection that came, and the name in the certificate of the client.
    /// `None` if the client does not speak TLS and HTTP/2.
    pub async fn accept(&self, stream: TcpStream) -> Option<(Connection, Option<String>)> {
        let secure = secure::accept(Arc::clone(&self.0), stream).await?;
        if secure.get_ref().1.alpn_protocol() != Some(b"h2") {
            return None;
        }
        let name = secure::client_name(&secure);
        Some((Connection(ConnectionKind::ToClient(Box::new(secure))), name))
    }
}

/// Headers as an array of `Header`.
#[must_use]
pub fn headers(map: &HeaderMap) -> u64 {
    shapes::headers_of_map(map, None)
}

/// Each of the headers in an array of `Header`, or `None` for one whose name or value is not allowed.
#[must_use]
pub fn header_pairs(array: u64) -> Vec<Option<(HeaderName, HeaderValue)>> {
    shapes::header_pairs_of(array)
}
