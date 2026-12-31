//! Passes requests that no file answers on to the server of `--api` (PKG-22), or to the service of
//! an app (PKG-30).

use std::fmt::{self, Display, Formatter, Write as _};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::build::dev::files;
use crate::build::dev::request::{self, Request};
use crate::build::page;

/// How long the server may take to accept a connection.
const CONNECTING: Duration = Duration::from_secs(5);

/// How long the server may take to take a request.
const SENDING: Duration = Duration::from_secs(60);

/// How many turns of `asterion dev` the server may send nothing, before its answer and inside of it:
/// about a minute. A stream that is quiet sends something every 15 seconds (PRG-24).
const PATIENCE: u32 = 6000;

/// The most that the head of an answer may have.
const MAX_HEAD: usize = 256 * 1024;

/// What the pages of the server get.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pages {
    /// Nothing: they are passed on as they are.
    AsTheyAre,
    /// The script of `asterion dev`.
    WithScript,
}

/// The server that gets the requests.
#[derive(Clone)]
pub(crate) struct Api {
    /// The name or address of the computer, and the port, as in `127.0.0.1:8082`.
    host: String,
    /// The path that every path is put after, without `/` at its end.
    base: String,
    pages: Pages,
}

/// Why the URL of `--api` cannot be used.
#[derive(Debug)]
pub(crate) struct BadApi(String);

impl Display for BadApi {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`--api {}` is not a URL that starts with `http://`, such as \
             `http://127.0.0.1:8082`",
            self.0
        )
    }
}

impl Api {
    /// The server at `url`, such as `http://127.0.0.1:8082` or `http://localhost:8082/api`.
    pub(crate) fn new(url: &str) -> Result<Self, BadApi> {
        let bad = || BadApi(url.to_owned());
        let rest = url.strip_prefix("http://").ok_or_else(bad)?;
        let (host, base) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        if host.is_empty() || host.contains(['@', '?', '#']) {
            return Err(bad());
        }
        let host = if host.contains(':') && !host.ends_with(']') {
            host.to_owned()
        } else {
            format!("{host}:80")
        };
        let base = base.trim_end_matches('/').to_owned();
        Ok(Self {
            host,
            base,
            pages: Pages::AsTheyAre,
        })
    }

    /// The service of an app at `address`.
    pub(crate) fn service(address: SocketAddr) -> Self {
        Self {
            host: address.to_string(),
            base: String::new(),
            pages: Pages::WithScript,
        }
    }

    /// Sends `request` to the server. Gives the exchange that brings its answer to `page`, or `None`
    /// after `page` got a response with the status 502 that says why there is none.
    pub(crate) fn forward(&self, request: &Request, page: TcpStream) -> Option<Forwarded> {
        let sent = self.ask(request).and_then(|server| {
            server.set_nonblocking(true)?;
            Ok(server)
        });
        match sent {
            Ok(server) => Some(Forwarded {
                api: self.clone(),
                server,
                page,
                stage: Stage::Head(Vec::new()),
                quiet: 0,
            }),
            Err(error) => {
                self.refuse(page, &error);
                None
            }
        }
    }

    /// Tells `page` that the server did not answer.
    fn refuse(&self, mut page: TcpStream, error: &io::Error) {
        let who = match self.pages {
            Pages::AsTheyAre => "the server of `--api`",
            Pages::WithScript => "the service",
        };
        let why = format!("{who} at {} did not answer: {error}", self.host);
        // A page that went away needs no answer.
        drop(page.write_all(&files::status("502 Bad Gateway", &why)));
        drop(page.shutdown(Shutdown::Write));
    }

    /// Sends `request` to the server.
    fn ask(&self, request: &Request) -> io::Result<TcpStream> {
        let address = self.host.to_socket_addrs()?.next();
        let address = address.ok_or_else(|| io::Error::other("the name has no address"))?;
        let mut stream = TcpStream::connect_timeout(&address, CONNECTING)?;
        stream.set_write_timeout(Some(SENDING))?;
        let mut head = format!(
            "{} {}{} HTTP/1.1\r\n",
            request.method, self.base, request.target
        );
        let keeps_host = request.headers.iter().any(|line| {
            line.split(':')
                .next()
                .is_some_and(|name| name.trim().eq_ignore_ascii_case("origin"))
        });
        let mut host = self.host.clone();
        for line in &request.headers {
            let name = line.split(':').next().unwrap_or_default().trim();
            if keeps_host && name.eq_ignore_ascii_case("host") {
                line.get(name.len().saturating_add(1)..)
                    .unwrap_or_default()
                    .trim()
                    .clone_into(&mut host);
            }
            let is_own = [
                "host",
                "connection",
                "keep-alive",
                "proxy-connection",
                "upgrade",
            ]
            .iter()
            .any(|own| name.eq_ignore_ascii_case(own));
            if !is_own {
                head.push_str(line);
                head.push_str("\r\n");
            }
        }
        // The server closes the connection after its answer, so the answer ends there.
        head.push_str("host: ");
        head.push_str(&host);
        head.push_str("\r\nconnection: close\r\n\r\n");
        stream.write_all(head.as_bytes())?;
        stream.write_all(&request.body)?;
        Ok(stream)
    }
}

/// A request that was passed on, and whose answer is on its way to the page.
pub(crate) struct Forwarded {
    api: Api,
    server: TcpStream,
    page: TcpStream,
    stage: Stage,
    /// For how many turns nothing came.
    quiet: u32,
}

/// How far an answer came.
enum Stage {
    /// The head is not whole yet: these are the bytes so far.
    Head(Vec<u8>),
    /// A page that gets the script once its body is whole.
    Page { head: String, body: Vec<u8> },
    /// Everything that comes goes to the page.
    Passing,
}

/// What a read of the server gave.
enum Came {
    Bytes(Vec<u8>),
    /// Nothing yet.
    Nothing,
    End,
}

impl Forwarded {
    /// Passes on what came since the last turn. `None` once the answer has ended.
    pub(crate) fn turn(mut self) -> Option<Self> {
        loop {
            let bytes = match self.read() {
                Ok(Came::Bytes(bytes)) => bytes,
                Ok(Came::Nothing) if self.quiet < PATIENCE => {
                    self.quiet = self.quiet.saturating_add(1);
                    return Some(self);
                }
                Ok(Came::Nothing) => {
                    self.end(&io::Error::from(ErrorKind::TimedOut));
                    return None;
                }
                Ok(Came::End) => {
                    self.end(&io::Error::other("it closed the connection"));
                    return None;
                }
                Err(error) => {
                    self.end(&error);
                    return None;
                }
            };
            self.quiet = 0;
            match self.take(bytes) {
                Ok(()) => {}
                Err(Stop::Server(error)) => {
                    self.end(&error);
                    return None;
                }
                // Dropping the connection tells the server that nobody listens any more.
                Err(Stop::Page) => return None,
            }
        }
    }

    fn read(&mut self) -> io::Result<Came> {
        let mut buffer = [0_u8; 16 * 1024];
        match self.server.read(&mut buffer) {
            Ok(0) => Ok(Came::End),
            Ok(count) => Ok(Came::Bytes(
                buffer.get(..count).unwrap_or_default().to_vec(),
            )),
            Err(error) if error.kind() == ErrorKind::WouldBlock => Ok(Came::Nothing),
            Err(error) if error.kind() == ErrorKind::Interrupted => Ok(Came::Nothing),
            Err(error) => Err(error),
        }
    }

    /// Takes the next bytes of the answer.
    fn take(&mut self, bytes: Vec<u8>) -> Result<(), Stop> {
        match &mut self.stage {
            Stage::Passing => self.page.write_all(&bytes).map_err(|_| Stop::Page),
            Stage::Page { body, .. } => {
                body.extend(bytes);
                Ok(())
            }
            Stage::Head(start) => {
                start.extend(bytes);
                let Some(end) = start.windows(4).position(|window| window == b"\r\n\r\n") else {
                    return if start.len() > MAX_HEAD {
                        let long = io::Error::other("the headers of its answer are too long");
                        Err(Stop::Server(long))
                    } else {
                        Ok(())
                    };
                };
                let body = start.split_off(end.saturating_add(4));
                let head = String::from_utf8_lossy(start).into_owned();
                if self.api.pages == Pages::WithScript && is_whole_page(&head) {
                    self.stage = Stage::Page { head, body };
                    return Ok(());
                }
                let written = self.page.write_all(start);
                self.stage = Stage::Passing;
                let written = written.and_then(|()| self.page.write_all(&body));
                written.map_err(|_| Stop::Page)
            }
        }
    }

    /// Ends the answer after the last byte of the server, or after `error`.
    fn end(mut self, error: &io::Error) {
        match self.stage {
            Stage::Head(_) => self.api.refuse(self.page, error),
            Stage::Page { head, body } => {
                drop(self.page.write_all(&with_script(&head, &body)));
                drop(self.page.shutdown(Shutdown::Write));
            }
            Stage::Passing => drop(self.page.shutdown(Shutdown::Write)),
        }
    }
}

/// Why no more of an answer is passed on.
enum Stop {
    /// The server sent something that is no answer.
    Server(io::Error),
    /// The page went away.
    Page,
}

/// The lines of the headers in `head`.
fn headers(head: &str) -> Vec<String> {
    let lines = head.trim_end().split("\r\n").skip(1);
    lines.map(str::to_owned).collect()
}

/// Whether the answer with `head` is a page of HTML whose whole body comes as it is.
fn is_whole_page(head: &str) -> bool {
    let headers = headers(head);
    let is_html = request::header(&headers, "content-type")
        .is_some_and(|kind| kind.to_ascii_lowercase().starts_with("text/html"));
    is_html
        && request::header(&headers, "content-length").is_some_and(|length| length != "0")
        && request::header(&headers, "content-encoding").is_none()
}

/// The page with `head` and `body`, with the script of `asterion dev` in it.
fn with_script(head: &str, body: &[u8]) -> Vec<u8> {
    let page = page::with_script(&String::from_utf8_lossy(body));
    let mut lines = head.trim_end().split("\r\n");
    let mut answer = format!("{}\r\n", lines.next().unwrap_or_default());
    for line in lines {
        if !line.to_ascii_lowercase().starts_with("content-length:") {
            answer.push_str(line);
            answer.push_str("\r\n");
        }
    }
    let _infallible = write!(answer, "content-length: {}\r\n\r\n{page}", page.len());
    answer.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::{Api, is_whole_page, with_script};

    // [PKG-22]
    #[test]
    fn the_url_of_the_api_gives_a_host_and_a_path() {
        let api = Api::new("http://127.0.0.1:8082").unwrap();
        assert_eq!(
            (api.host.as_str(), api.base.as_str()),
            ("127.0.0.1:8082", "")
        );
        let api = Api::new("http://localhost/api/").unwrap();
        assert_eq!(
            (api.host.as_str(), api.base.as_str()),
            ("localhost:80", "/api")
        );
        assert!(Api::new("https://example.com").is_err());
        assert!(Api::new("127.0.0.1:8082").is_err());
        assert!(Api::new("http:///x").is_err());
    }

    // [PKG-30]
    #[test]
    fn a_page_of_the_service_gets_the_script_and_its_new_length() {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 13\r\n\r\n";
        assert!(is_whole_page(head));
        assert!(!is_whole_page(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n"
        ));
        let page = String::from_utf8(with_script(head, b"<p>hi</p></body>")).unwrap();
        let (head, body) = page.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            head,
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\ncontent-length: {}",
                body.len()
            )
        );
        assert!(body.starts_with("<p>hi</p><script") && body.contains("EventSource"));
    }
}
