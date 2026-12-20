//! Where a request goes: the scheme, host, and port of a URL, and the path that the request asks
//! for (PRG-16).

use hyper::Uri;

use crate::problems::HttpProblem;

/// The ports that `fetch` refuses to send requests to, from the standard of `fetch`.
const BAD_PORTS: [u16; 82] = [
    1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102,
    103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465,
    512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993,
    995, 1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668,
    6669, 6679, 6697, 10080,
];

/// Whether the connection is encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Scheme {
    /// `http`: plain TCP.
    Plain,
    /// `https`: TLS over TCP, with the certificate of the server checked.
    Tls,
}

/// Where a request goes.
pub(super) struct Target {
    pub(super) scheme: Scheme,
    pub(super) host: String,
    pub(super) port: u16,
    /// The host and port, as the header `Host` gives them.
    pub(super) authority: String,
    /// The path and the query.
    pub(super) path: String,
}

/// The target of a URL with `http` or `https`. A URL that cannot be read is `BadUrl`, as one
/// without a scheme is outside of a browser.
pub(super) fn target(url: &str) -> Result<Target, HttpProblem> {
    let parsed = Uri::try_from(url).map_err(|_| HttpProblem::BadUrl)?;
    let (scheme, default_port) = match parsed.scheme_str() {
        Some("http") => (Scheme::Plain, 80),
        Some("https") => (Scheme::Tls, 443),
        Some(_) | None => return Err(HttpProblem::BadUrl),
    };
    let authority = parsed.authority().ok_or(HttpProblem::BadUrl)?;
    let port = authority.port_u16().unwrap_or(default_port);
    if BAD_PORTS.contains(&port) {
        return Err(HttpProblem::NoAnswer(
            "no answer came (bad port)".to_owned(),
        ));
    }
    let host = authority.host();
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    Ok(Target {
        scheme,
        host: host.to_lowercase(),
        port,
        authority: authority_text(host, port, default_port),
        path: parsed
            .path_and_query()
            .map_or("/", |path| path.as_str())
            .to_owned(),
    })
}

/// The host and port as the header `host` gives them: the host in lower case, and the port only
/// when it is not the default port of the scheme.
fn authority_text(host: &str, port: u16, default_port: u16) -> String {
    let host = host.to_lowercase();
    let shown = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    if port == default_port {
        shown
    } else {
        format!("{shown}:{port}")
    }
}

#[cfg(test)]
mod tests {
    use super::{Scheme, target};
    use crate::problems::HttpProblem;

    #[test]
    fn urls_give_their_target() {
        let found = target("http://[::1]:8080/a?b=1").ok();
        let found = found.map(|found| (found.host, found.port, found.authority, found.path));
        let expected = (
            "::1".to_owned(),
            8080,
            "[::1]:8080".to_owned(),
            "/a?b=1".to_owned(),
        );
        assert_eq!(found, Some(expected));
        assert!(matches!(target("/notes"), Err(HttpProblem::BadUrl)));
        assert!(matches!(target("ftp://a/"), Err(HttpProblem::BadUrl)));
    }

    #[test]
    fn https_urls_are_encrypted_on_port_443_unless_they_say_another() {
        let found = target("https://example.com/a").ok();
        let found = found.map(|found| (found.scheme, found.port, found.authority));
        assert_eq!(found, Some((Scheme::Tls, 443, "example.com".to_owned())));
        let other = target("https://example.com:8443").ok();
        assert_eq!(other.map(|found| found.port), Some(8443));
        let plain = target("http://example.com").ok();
        assert_eq!(plain.map(|found| found.scheme), Some(Scheme::Plain));
    }

    // [PRG-16]
    #[test]
    fn the_host_header_is_lower_case_and_omits_the_default_port() {
        let plain = target("http://Example.COM:80/a").ok();
        assert_eq!(
            plain.map(|found| found.authority),
            Some("example.com".to_owned())
        );
        let secure = target("https://Example.COM:443/a").ok();
        assert_eq!(
            secure.map(|found| found.authority),
            Some("example.com".to_owned())
        );
        let other = target("https://Example.COM:8443/a").ok();
        assert_eq!(
            other.map(|found| found.authority),
            Some("example.com:8443".to_owned())
        );
        let ipv6 = target("http://[::1]:80/a").ok();
        assert_eq!(ipv6.map(|found| found.authority), Some("[::1]".to_owned()));
    }
}
