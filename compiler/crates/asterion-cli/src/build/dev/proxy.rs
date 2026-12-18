//! Passes requests that no file answers on to the server of `--api` (PKG-22).

use std::fmt::{self, Display, Formatter};
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::build::dev::files;
use crate::build::dev::request::Request;

/// How long the server of `--api` may take to accept a connection.
const CONNECTING: Duration = Duration::from_secs(5);

/// How long the server of `--api` may take to answer.
const ANSWERING: Duration = Duration::from_secs(60);

/// The server of `--api`.
pub(crate) struct Api {
    /// The name or address of the computer, and the port, as in `127.0.0.1:8082`.
    host: String,
    /// The path that every path is put after, without `/` at its end.
    base: String,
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
        Ok(Self { host, base })
    }

    /// The answer of the server to `request`, or a response with the status 502 that says why
    /// there is none.
    pub(crate) fn forward(&self, request: &Request) -> Vec<u8> {
        self.ask(request).unwrap_or_else(|error| {
            let why = format!(
                "the server of `--api` at {} did not answer: {error}",
                self.host
            );
            files::status("502 Bad Gateway", &why)
        })
    }

    fn ask(&self, request: &Request) -> io::Result<Vec<u8>> {
        let address = self.host.to_socket_addrs()?.next();
        let address = address.ok_or_else(|| io::Error::other("the name has no address"))?;
        let mut stream = TcpStream::connect_timeout(&address, CONNECTING)?;
        stream.set_read_timeout(Some(ANSWERING))?;
        stream.set_write_timeout(Some(ANSWERING))?;
        let mut head = format!(
            "{} {}{} HTTP/1.1\r\n",
            request.method, self.base, request.target
        );
        for line in &request.headers {
            let name = line.split(':').next().unwrap_or_default().trim();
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
        head.push_str(&self.host);
        head.push_str("\r\nconnection: close\r\n\r\n");
        stream.write_all(head.as_bytes())?;
        stream.write_all(&request.body)?;
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer)?;
        if answer.is_empty() {
            return Err(io::Error::other("it closed the connection"));
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::Api;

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
}
