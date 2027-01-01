//! Proxies: programs that connect to a server for this one. A request to `http` goes to the proxy with its whole URL,
//! and for `https` the proxy is asked for a connection to the server (`CONNECT`, RFC 9110, 9.3.6), so it sees nothing
//! of what goes through.

use std::env;
use std::io;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};

use hyper::header::HeaderValue;
use std::os::fd::{AsFd, BorrowedFd};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;

use super::target::{self, Place, Scheme, Target};
use crate::problems::HttpProblem;

/// The port of a proxy whose address names none, as curl has it.
const USUAL_PORT: u16 = 1080;

/// The most bytes of the answer of a proxy before the connection is there.
const MOST_OF_ANSWER: usize = 16 * 1024;

/// A proxy.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Proxy {
    pub(super) host: String,
    pub(super) port: u16,
    /// The header `proxy-authorization`, if its address has a name and a password.
    pub(super) login: Option<String>,
}

impl Proxy {
    /// Reads `http://name:password@proxy.example.com:3128`, also without the scheme.
    fn read(text: &str) -> Option<Proxy> {
        let rest = match text.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
            Some(_) => return None,
            None => text,
        };
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let (login, server) = match rest.rsplit_once('@') {
            Some((login, server)) => (Some(login), server),
            None => (None, rest),
        };
        let Place { host, port } = target::place(server, USUAL_PORT)?;
        let login = login.map(|login| format!("Basic {}", base64(&decoded(login))));
        Some(Proxy { host, port, login })
    }

    /// The value of the header `proxy-authorization`.
    pub(super) fn authorization(&self) -> Option<HeaderValue> {
        let mut value = HeaderValue::from_str(self.login.as_deref()?).ok()?;
        value.set_sensitive(true);
        Some(value)
    }
}

/// The proxy for a target: the one that the program names, or that of the environment.
pub(super) fn of(target: &Target, named: Option<&str>) -> Result<Option<Arc<Proxy>>, HttpProblem> {
    if let Some(named) = named {
        let wrong = || HttpProblem::Other("the address of the proxy cannot be read".to_owned());
        return Proxy::read(named)
            .map(|proxy| Some(Arc::new(proxy)))
            .ok_or_else(wrong);
    }
    let environment = Environment::get();
    let proxy = match target.scheme {
        Scheme::Plain => &environment.http,
        Scheme::Tls => &environment.https,
    };
    Ok(proxy
        .as_ref()
        .filter(|_| !environment.leaves_out(&target.host, target.port))
        .map(Arc::clone))
}

/// What the environment says of proxies, with the names that curl reads.
struct Environment {
    http: Option<Arc<Proxy>>,
    https: Option<Arc<Proxy>>,
    /// The servers that are asked without a proxy.
    without: Vec<String>,
}

impl Environment {
    /// Read once, when the first request is sent.
    fn get() -> &'static Environment {
        static READ: OnceLock<Environment> = OnceLock::new();
        READ.get_or_init(|| {
            let value = |names: &[&str]| {
                let mut values = names.iter().filter_map(|name| env::var(name).ok());
                values.find(|value| !value.is_empty())
            };
            let proxy = |names: &[&str]| value(names).and_then(|text| Proxy::read(&text));
            // Not `HTTP_PROXY`: a server that runs a program for each request puts the header `proxy` of the client there.
            Environment {
                http: proxy(&["http_proxy", "all_proxy", "ALL_PROXY"]).map(Arc::new),
                https: proxy(&["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"])
                    .map(Arc::new),
                without: value(&["no_proxy", "NO_PROXY"])
                    .unwrap_or_default()
                    .split(',')
                    .map(|name| name.trim().to_ascii_lowercase())
                    .filter(|name| !name.is_empty())
                    .collect(),
            }
        })
    }

    /// Whether a server is asked without a proxy: this machine, `*`, and a name of the list with all names below it.
    fn leaves_out(&self, host: &str, port: u16) -> bool {
        let is_here = host == "localhost"
            || host.ends_with(".localhost")
            || host
                .parse()
                .is_ok_and(|address: IpAddr| address.is_loopback());
        is_here || self.without.iter().any(|entry| fits(entry, host, port))
    }
}

/// Whether an entry of `no_proxy` is about a server.
fn fits(entry: &str, host: &str, port: u16) -> bool {
    if entry == "*" {
        return true;
    }
    let (name, only) = match entry.rsplit_once(':') {
        Some((name, only)) if !name.contains(':') => (name, only.parse().ok()),
        _ => (entry, None),
    };
    let name = name.trim_start_matches(['.', '*']).trim_matches(['[', ']']);
    let is_name = host == name
        || host
            .strip_suffix(name)
            .is_some_and(|before| before.ends_with('.'));
    is_name && only.is_none_or(|only: u16| only == port)
}

/// A connection to a target, after the answer of a proxy. Bytes that came after that answer are
/// given to TLS or HTTP before the connection itself is read.
pub(super) struct Stream {
    stream: TcpStream,
    rest: Vec<u8>,
    at: usize,
}

impl Stream {
    fn new(stream: TcpStream, rest: Vec<u8>) -> Stream {
        Stream {
            stream,
            rest,
            at: 0,
        }
    }

    pub(super) fn plain(stream: TcpStream) -> Stream {
        Stream::new(stream, Vec::new())
    }

    /// The TCP connection below.
    #[cfg(feature = "tls")]
    pub(super) fn tcp(&self) -> &TcpStream {
        &self.stream
    }
}

impl AsFd for Stream {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.stream.as_fd()
    }
}

impl AsyncRead for Stream {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.at < this.rest.len() {
            let left = this.rest.get(this.at..).unwrap_or_default();
            let count = left.len().min(buffer.remaining());
            let head = left.get(..count).unwrap_or_default();
            buffer.put_slice(head);
            this.at = this.at.saturating_add(count);
            if this.at == this.rest.len() {
                this.rest = Vec::new();
                this.at = 0;
            }
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut this.stream).poll_read(context, buffer)
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(context, bytes)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write_vectored(context, parts)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(context)
    }
}

/// Why a connection to a target is not there.
fn lost(_: io::Error) -> HttpProblem {
    HttpProblem::NotConnected("the proxy closed the connection".to_owned())
}

/// The answer of a proxy, and the bytes after it.
async fn answer_head(stream: &mut TcpStream) -> Result<(Vec<u8>, Vec<u8>), HttpProblem> {
    let mut head = Vec::with_capacity(256);
    let mut buffer = [0_u8; 4096];
    loop {
        if let Some(end) = head.windows(4).position(|window| window == b"\r\n\r\n") {
            let end = end.saturating_add(4);
            let rest = head.split_off(end);
            return Ok((head, rest));
        }
        if head.len() >= MOST_OF_ANSWER {
            return Err(HttpProblem::NotConnected(
                "the proxy sent an answer that is not valid".to_owned(),
            ));
        }
        let want = MOST_OF_ANSWER.saturating_sub(head.len()).min(buffer.len());
        let Some(place) = buffer.get_mut(..want) else {
            return Err(HttpProblem::NotConnected(
                "the proxy sent an answer that is not valid".to_owned(),
            ));
        };
        let read = stream.read(place).await.map_err(lost)?;
        let Some(got) = place.get(..read) else {
            return Err(lost(io::Error::from(io::ErrorKind::UnexpectedEof)));
        };
        if got.is_empty() {
            return Err(lost(io::Error::from(io::ErrorKind::UnexpectedEof)));
        }
        head.extend_from_slice(got);
    }
}

/// Asks the proxy at the other end of `stream` for a connection to the target.
pub(super) async fn tunnel(
    mut stream: TcpStream,
    proxy: &Proxy,
    target: &Target,
) -> Result<Stream, HttpProblem> {
    let place = Place {
        host: target.host.clone(),
        port: target.port,
    };
    // The port is always there.
    let place = place.text(0);
    let mut asked = format!("CONNECT {place} HTTP/1.1\r\nhost: {place}\r\n");
    if let Some(login) = &proxy.login {
        asked.push_str("proxy-authorization: ");
        asked.push_str(login);
        asked.push_str("\r\n");
    }
    asked.push_str("\r\n");
    stream.write_all(asked.as_bytes()).await.map_err(lost)?;
    let (head, rest) = answer_head(&mut stream).await?;
    let line = String::from_utf8_lossy(&head);
    let status = line.split(' ').nth(1).unwrap_or_default();
    if status.len() == 3 && status.starts_with('2') {
        return Ok(Stream::new(stream, rest));
    }
    let status = status.get(..3).unwrap_or("none");
    Err(HttpProblem::NotConnected(format!(
        "the proxy refused it with status {status}"
    )))
}

/// The bytes that a text with `%` codes stands for.
fn decoded(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        let code = after.get(..2).filter(|_| *first == b'%');
        let code = code.and_then(|digits| str::from_utf8(digits).ok());
        let code = code.and_then(|digits| u8::from_str_radix(digits, 16).ok());
        out.push(code.unwrap_or(*first));
        rest = after
            .get(if code.is_some() { 2 } else { 0 }..)
            .unwrap_or_default();
    }
    out
}

/// Bytes in base64, for the header with the login.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let byte = |place: usize| u32::from(part.get(place).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for place in 0..4 {
            let letter = (bits >> (18 - 6 * place)) & 63;
            let letter = usize::try_from(letter).ok().and_then(|at| LETTERS.get(at));
            out.push(if place > part.len() {
                '='
            } else {
                letter.map_or('=', |letter| char::from(*letter))
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Proxy, base64, fits};

    // [PRG-187]
    #[test]
    fn the_address_of_a_proxy_can_have_a_login() {
        let read = Proxy::read("http://ada:s%40t@Proxy.test:3128/");
        let right = Proxy {
            host: "proxy.test".to_owned(),
            port: 3128,
            login: Some(format!("Basic {}", base64(b"ada:s@t"))),
        };
        assert_eq!(read, Some(right));
        assert_eq!(
            Proxy::read("proxy.test").map(|proxy| proxy.port),
            Some(1080)
        );
        assert_eq!(Proxy::read("socks5://proxy.test"), None);
        assert_eq!(base64(b"ada:s@t"), "YWRhOnNAdA==");
        assert_eq!(
            (base64(b"a"), base64(b"ab"), base64(b"")),
            ("YQ==".into(), "YWI=".into(), String::new())
        );
    }

    // [PRG-187]
    #[test]
    fn a_name_without_a_proxy_is_for_all_below_it() {
        assert!(fits("example.com", "example.com", 443));
        assert!(fits(".example.com", "a.example.com", 443));
        assert!(!fits("example.com", "notexample.com", 443));
        assert!(fits("example.com:8080", "example.com", 8080));
        assert!(!fits("example.com:8080", "example.com", 443));
        assert!(fits("::1", "::1", 80));
        assert!(fits("*", "a", 1));
    }

    // [PRG-187]
    #[test]
    fn the_answer_of_a_proxy_keeps_the_bytes_after_it() {
        use std::time::Duration;

        use asterion_runtime_io::reactor;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::{TcpListener, TcpStream};

        use super::Proxy;
        use super::tunnel;
        use crate::client::target::target;

        reactor::tokio().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = reactor::begin_for(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut asked = [0_u8; 1024];
                let count = stream.read(&mut asked).await.unwrap();
                let asked = String::from_utf8_lossy(&asked[..count]).into_owned();
                stream.write_all(b"HTTP/1.1 200 ").await.unwrap();
                tokio::time::sleep(Duration::from_millis(5)).await;
                stream
                    .write_all(b"Connection established\r\nx-a: b\r\n\r\nrest-of-tunnel")
                    .await
                    .unwrap();
                asked
            });
            let stream = TcpStream::connect(address).await.unwrap();
            let proxy = Proxy {
                host: "proxy.test".to_owned(),
                port: address.port(),
                login: None,
            };
            let target = target("https://example.test:8443/").unwrap();
            let mut stream = tunnel(stream, &proxy, &target).await.unwrap();
            let mut rest = [0_u8; 14];
            stream.read_exact(&mut rest).await.unwrap();
            assert_eq!(&rest, b"rest-of-tunnel");
            let asked = server.await.unwrap();
            assert!(asked.starts_with("CONNECT example.test:8443 HTTP/1.1\r\n"));
        });
    }
}
