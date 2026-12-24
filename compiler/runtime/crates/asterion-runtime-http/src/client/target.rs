//! Where a request goes: the scheme, host, and port of a URL, and the path that the request asks
//! for (PRG-16). `std/net/urls` read the URL of the program before and wrote it in its one form. The addresses that
//! answers point to come here as they are, and one that two programs could read in two ways is refused.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use super::proxies::Proxy;
use super::tls::Identity;
use crate::problems::HttpProblem;

/// Whether the connection is encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Scheme {
    /// `http`: plain TCP.
    Plain,
    /// `https`: TLS over TCP, with the certificate of the server checked.
    Tls,
}

impl Scheme {
    /// Its port if a URL names none.
    fn port(self) -> u16 {
        match self {
            Scheme::Plain => 80,
            Scheme::Tls => 443,
        }
    }
}

/// Where a request goes.
pub(super) struct Target {
    pub(super) scheme: Scheme,
    /// The name or the address of the server, without brackets.
    pub(super) host: String,
    pub(super) port: u16,
    /// The host and port, as the header `Host` gives them.
    pub(super) authority: String,
    /// The path and the query.
    pub(super) path: String,
    /// The certificate that the client presents, and the roots that it trusts, if they are not the usual ones.
    pub(super) identity: Option<Identity>,
    /// The proxy that the connection goes through.
    pub(super) proxy: Option<Arc<Proxy>>,
    /// Whether the connection goes on in another protocol, which only HTTP/1.1 has.
    pub(super) goes_on: bool,
}

/// The target of a URL with `http` or `https`.
pub(super) fn target(url: &str) -> Result<Target, HttpProblem> {
    let (scheme, rest) = url.split_once("://").ok_or(HttpProblem::BadUrl)?;
    let scheme = if scheme.eq_ignore_ascii_case("http") {
        Scheme::Plain
    } else if scheme.eq_ignore_ascii_case("https") {
        Scheme::Tls
    } else {
        return Err(HttpProblem::BadUrl);
    };
    let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at_checked(end).ok_or(HttpProblem::BadUrl)?;
    let place = place(authority, scheme.port()).ok_or(HttpProblem::BadUrl)?;
    Ok(Target {
        scheme,
        authority: place.text(scheme.port()),
        host: place.host,
        port: place.port,
        path: request_path(path),
        identity: None,
        proxy: None,
        goes_on: false,
    })
}

/// A server: its name or its address, without brackets, and its port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) host: String,
    pub(super) port: u16,
}

impl Place {
    /// The host and the port as the header `host` gives them: the port only if it is not `usual`.
    pub(super) fn text(&self, usual: u16) -> String {
        let shown = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == usual {
            shown
        } else {
            format!("{shown}:{}", self.port)
        }
    }
}

/// Reads `example.com:8080` or `[::1]`. `None` for a user, a password, and anything else that is no server.
pub(super) fn place(text: &str, usual: u16) -> Option<Place> {
    let (host, port) = if let Some(rest) = text.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let host: Ipv6Addr = host.parse().ok()?;
        let port = after.strip_prefix(':');
        if port.is_none() && !after.is_empty() {
            return None;
        }
        (host.to_string(), port)
    } else {
        let (host, port) = text
            .split_once(':')
            .map_or((text, None), |(host, port)| (host, Some(port)));
        (name(host)?, port)
    };
    let port = match port.filter(|port| !port.is_empty()) {
        Some(port) if port.bytes().all(|byte| byte.is_ascii_digit()) => port.parse().ok()?,
        Some(_) => return None,
        None => usual,
    };
    Some(Place { host, port })
}

/// A name in small letters, or an IPv4 address in its usual form. Other forms, such as `0x7f.1`, are the address of
/// this machine for some programs and a name for others.
fn name(text: &str) -> Option<String> {
    let is_right =
        |byte: u8| byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=`{}\"".contains(&byte);
    if text.is_empty() || !text.bytes().all(is_right) {
        return None;
    }
    let name = text.to_ascii_lowercase();
    let last = name
        .trim_end_matches('.')
        .rsplit('.')
        .next()
        .unwrap_or_default();
    let is_number = last.bytes().all(|byte| byte.is_ascii_digit()) || last.starts_with("0x");
    if is_number {
        return name
            .parse::<Ipv4Addr>()
            .ok()
            .map(|address| address.to_string());
    }
    Some(name)
}

/// The path and query of a URL, written as a request asks for them.
fn request_path(rest: &str) -> String {
    let (path, query) = rest
        .split_once('?')
        .map_or((rest, None), |(path, query)| (path, Some(query)));
    let path = without_dots(&encoded(path));
    match query {
        Some(query) => format!("{path}?{}", encoded(query)),
        None => path,
    }
}

/// `text` with bytes that cannot stand in a request written as `%` codes.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte > b' ' && byte < 0x7f && !b"\"<>`{}".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A path without its segments `.` and `..`.
pub(super) fn without_dots(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    let mut parts = path.split('/').skip(1).peekable();
    while let Some(segment) = parts.next() {
        let is_last = parts.peek().is_none();
        match segment.to_ascii_lowercase().replace("%2e", ".").as_str() {
            "." if is_last => segments.push(""),
            "." => {}
            ".." => {
                segments.pop();
                if is_last {
                    segments.push("");
                }
            }
            _ => segments.push(segment),
        }
    }
    format!("/{}", segments.join("/"))
}

#[cfg(test)]
mod tests {
    use super::{Scheme, target};

    /// The scheme, the host, the port, the header `host`, and the path for a URL.
    fn read(url: &str) -> Option<(Scheme, String, u16, String, String)> {
        let found = target(url).ok()?;
        let host = (found.scheme, found.host, found.port);
        Some((host.0, host.1, host.2, found.authority, found.path))
    }

    fn right(
        host: &str,
        port: u16,
        authority: &str,
        path: &str,
    ) -> Option<(String, u16, String, String)> {
        Some((host.to_owned(), port, authority.to_owned(), path.to_owned()))
    }

    // [PRG-16]
    #[test]
    fn urls_give_their_target() {
        let without_scheme =
            |url: &str| read(url).map(|found| (found.1, found.2, found.3, found.4));
        assert_eq!(
            without_scheme("http://[::1]:8080/a?b=1"),
            right("::1", 8080, "[::1]:8080", "/a?b=1")
        );
        assert_eq!(
            without_scheme("https://Example.COM:443"),
            right("example.com", 443, "example.com", "/")
        );
        assert_eq!(
            without_scheme("http://127.0.0.1:80/../x/%2e/\u{e9}?q=\u{e9}#x"),
            right("127.0.0.1", 80, "127.0.0.1", "/x/%C3%A9?q=%C3%A9")
        );
        assert_eq!(read("https://a").map(|found| found.0), Some(Scheme::Tls));
    }

    // [PRG-181]
    #[test]
    fn what_programs_read_in_two_ways_is_no_target() {
        let wrong = [
            "/notes",
            "ftp://a/",
            "http://user:secret@a/",
            "http://0x7f.1/",
            "http://2130706433/",
            "http://010.0.0.1/",
            "http://a\\b/",
            "http://b\u{fc}cher.de/",
            "http://a:1:2/",
            "http://a:+80/",
            "http://[::1]x/",
            "http://",
        ];
        for url in wrong {
            assert!(target(url).is_err(), "{url}");
        }
    }
}
