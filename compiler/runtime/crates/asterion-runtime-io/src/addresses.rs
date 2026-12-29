//! Addresses of the network as text: `host:port`, with brackets around a host with `:` in it, as
//! the JavaScript target reads and writes them (PRG-17).

use std::net::SocketAddr;

/// A host and a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// The name or the number of the host, without brackets.
    pub host: String,
    /// The port.
    pub port: u16,
}

/// Reads `host:port` or `[host]:port`. `None` if it cannot be read.
#[must_use]
pub fn parse(text: &str) -> Option<Address> {
    let (host, port) = if let Some(rest) = text.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        (host, rest.strip_prefix(':')?)
    } else {
        let (host, port) = text.split_once(':')?;
        if port.contains(':') {
            return None;
        }
        (host, port)
    };
    // No host has such characters, and the system would ask the network for it.
    let is_wrong = |byte: u8| !byte.is_ascii_graphic() || b"/\\?#@\"<>".contains(&byte);
    if host.bytes().any(is_wrong) {
        return None;
    }
    if host.is_empty() || port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let port = port.parse().ok()?;
    Some(Address {
        host: host.to_owned(),
        port,
    })
}

/// The text of an address of a socket. A server that listens for IPv6 as well sees a client with IPv4 as
/// `::ffff:192.0.2.7`, whose address is `192.0.2.7`.
#[must_use]
pub fn text(address: SocketAddr) -> String {
    match SocketAddr::new(address.ip().to_canonical(), address.port()) {
        SocketAddr::V4(address) => format!("{}:{}", address.ip(), address.port()),
        SocketAddr::V6(address) => format!("[{}]:{}", address.ip(), address.port()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Address, parse, text};

    #[test]
    fn addresses_are_read_as_javascript_reads_them() {
        let local = Address {
            host: "127.0.0.1".to_owned(),
            port: 80,
        };
        assert_eq!(parse("127.0.0.1:80"), Some(local));
        assert_eq!(
            parse("[::1]:0").map(|found| found.host),
            Some("::1".to_owned())
        );
        assert_eq!(parse("::1:80"), None);
        assert_eq!(parse(":80"), None);
        assert_eq!(parse("host:99999"), None);
        assert_eq!(parse("host:8a"), None);
        assert_eq!(text("[::1]:8".parse().unwrap()), "[::1]:8");
        assert_eq!(text("[::ffff:192.0.2.7]:8".parse().unwrap()), "192.0.2.7:8");
    }
}
