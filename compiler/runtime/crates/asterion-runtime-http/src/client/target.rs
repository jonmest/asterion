//! Where a request goes: the scheme, host, and port of a URL, and the path that the request asks
//! for (PRG-16). A URL is read as a browser reads it: the host is in lower case, non-ASCII
//! characters are written in their ASCII form, the path is %-encoded and without dots, and the
//! fragment is left out.

use super::tls::Identity;
use crate::problems::HttpProblem;

/// The ports that `fetch` refuses to send requests to, from the standard of `fetch`.
const BAD_PORTS: [u16; 82] = [
    1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102,
    103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465,
    512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993,
    995, 1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668,
    6669, 6679, 6697, 10080,
];

/// The letters and digits of a punycode number (RFC 3492).
const PUNYCODE_BASE: u32 = 36;
/// The smallest threshold of a punycode number.
const PUNYCODE_MIN: u32 = 1;
/// The largest threshold of a punycode number.
const PUNYCODE_MAX: u32 = 26;
/// The skew of a punycode bias.
const PUNYCODE_SKEW: u32 = 38;
/// The damping of a punycode bias.
const PUNYCODE_DAMP: u32 = 700;
/// The first bias of punycode.
const PUNYCODE_INITIAL_BIAS: u32 = 72;
/// The first code point that punycode encodes.
const PUNYCODE_INITIAL_N: u32 = 128;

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
    /// The certificate that the client presents, if the server asks for one.
    pub(super) identity: Option<Identity>,
    /// Whether the connection goes on in another protocol, which only HTTP/1.1 has.
    pub(super) goes_on: bool,
}

/// A host as it is written in a URL: a name, or an IPv6 address between brackets.
enum Host {
    /// A name, which may have characters outside ASCII.
    Name(String),
    /// An IPv6 address, without its brackets.
    Ip(String),
}

impl Host {
    /// The ASCII form of the host, if it is valid.
    fn ascii(self) -> Option<String> {
        match self {
            Host::Name(name) => ascii_name(&name),
            Host::Ip(ip) => Some(ip),
        }
    }
}

/// Which part of a URL is being written with `%` codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The path of a request.
    Path,
    /// The query of a request.
    Query,
}

/// Whether `label` is the first part of a punycode number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The first part.
    First,
    /// Every other part.
    Rest,
}

/// The target of a URL with `http` or `https`. A URL that cannot be read is `BadUrl`, as one
/// without a scheme is outside of a browser.
pub(super) fn target(url: &str) -> Result<Target, HttpProblem> {
    let Some((scheme_text, rest)) = url.split_once("://") else {
        return Err(HttpProblem::BadUrl);
    };
    let (scheme, default_port) = if scheme_text.eq_ignore_ascii_case("http") {
        (Scheme::Plain, 80)
    } else if scheme_text.eq_ignore_ascii_case("https") {
        (Scheme::Tls, 443)
    } else {
        return Err(HttpProblem::BadUrl);
    };
    let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let authority = rest.get(..end).ok_or(HttpProblem::BadUrl)?;
    let remainder = rest.get(end..).ok_or(HttpProblem::BadUrl)?;
    let (host, port) = parse_authority(authority, default_port, url)?;
    if BAD_PORTS.contains(&port) {
        return Err(HttpProblem::NoAnswer(
            "no answer came (bad port)".to_owned(),
        ));
    }
    let host = host.ascii().ok_or(HttpProblem::BadUrl)?;
    if host.is_empty() {
        return Err(HttpProblem::BadUrl);
    }
    Ok(Target {
        scheme,
        host: host.clone(),
        port,
        authority: authority_text(&host, port, default_port),
        path: request_path(remainder),
        identity: None,
        goes_on: false,
    })
}

/// Reads the host and port of an authority, and refuses a URL with credentials.
fn parse_authority(
    authority: &str,
    default_port: u16,
    url: &str,
) -> Result<(Host, u16), HttpProblem> {
    if authority.contains('@') {
        let message = format!(
            "no answer came (Request cannot be constructed from a URL that includes credentials: {url})"
        );
        return Err(HttpProblem::NoAnswer(message));
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, after) = rest.split_once(']').ok_or(HttpProblem::BadUrl)?;
        let port = if after.is_empty() {
            default_port
        } else {
            let text = after.strip_prefix(':').ok_or(HttpProblem::BadUrl)?;
            parse_port(text, default_port)?
        };
        return Ok((Host::Ip(host.to_lowercase()), port));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, text)) => (host, parse_port(text, default_port)?),
        None => (authority, default_port),
    };
    if host.is_empty() {
        return Err(HttpProblem::BadUrl);
    }
    Ok((Host::Name(host.to_owned()), port))
}

/// Reads the port of an authority, or the default port if it is empty.
fn parse_port(text: &str, default_port: u16) -> Result<u16, HttpProblem> {
    if text.is_empty() {
        return Ok(default_port);
    }
    text.parse::<u16>().map_err(|_| HttpProblem::BadUrl)
}

/// The host and port as the header `host` gives them: the host in lower case, and the port only
/// when it is not the default port of the scheme.
fn authority_text(host: &str, port: u16, default_port: u16) -> String {
    let shown = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    if port == default_port {
        shown
    } else {
        format!("{shown}:{port}")
    }
}

/// The path and query of a URL, written as a request asks for them.
fn request_path(remainder: &str) -> String {
    let (path, query) = if let Some(query) = remainder.strip_prefix('?') {
        ("/", Some(query))
    } else if let Some((path, query)) = remainder.split_once('?') {
        (path, Some(query))
    } else if remainder.is_empty() {
        ("/", None)
    } else {
        (remainder, None)
    };
    let path = encode_part(path, Part::Path);
    let path = without_dots(&path);
    match query {
        Some(query) => format!("{path}?{}", encode_part(query, Part::Query)),
        None => path,
    }
}

/// `text` with bytes that cannot stand in `part` written as `%` codes.
fn encode_part(text: &str, part: Part) -> String {
    let mut out = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        if needs_code(byte, part) {
            out.push('%');
            out.push(hex_digit(byte >> 4));
            out.push(hex_digit(byte & 0x0f));
        } else {
            out.push(char::from(byte));
        }
    }
    out
}

/// Whether `byte` is written as a `%` code in `part`.
fn needs_code(byte: u8, part: Part) -> bool {
    if byte == b' ' || !(0x20..0x7f).contains(&byte) {
        return true;
    }
    if b"\"<>`{}".contains(&byte) {
        return true;
    }
    part == Part::Query && byte == b'\''
}

/// One of the two digits of a `%` code.
fn hex_digit(value: u8) -> char {
    let digits = b"0123456789ABCDEF";
    let digit = digits.get(usize::from(value)).copied().unwrap_or(b'0');
    char::from(digit)
}

/// A path without its segments `.` and `..`.
fn without_dots(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    let count = parts.len();
    let mut segments: Vec<&str> = Vec::new();
    for (index, segment) in parts.into_iter().enumerate() {
        let last = index + 1 == count;
        match segment {
            "." if last => segments.push(""),
            "." => {}
            ".." => {
                segments.pop();
                if last {
                    segments.push("");
                }
            }
            other => segments.push(other),
        }
    }
    format!("/{}", segments.join("/"))
}

/// The ASCII form of a host name: lower case, with full-width characters as ASCII, and each label
/// that is not ASCII written with punycode as IDNA says.
fn ascii_name(name: &str) -> Option<String> {
    let mut normalized = String::new();
    for character in name.chars() {
        let character = width_character(character)?;
        normalized.extend(character.to_lowercase());
    }
    let mut labels: Vec<String> = Vec::new();
    for label in normalized.split('.') {
        if label.is_ascii() {
            if label.chars().any(|character| !is_ascii_host(character)) {
                return None;
            }
            labels.push(label.to_owned());
        } else {
            if label.chars().any(|character| !is_host_character(character)) {
                return None;
            }
            let characters: Vec<char> = label.chars().collect();
            let encoded = punycode(&characters)?;
            labels.push(format!("xn--{encoded}"));
        }
    }
    Some(labels.join("."))
}

/// A character as IDNA maps its compatibility form: full-width ASCII letters and digits become
/// ASCII, and the full-width full stop and the ideographic space become a full stop.
fn width_character(character: char) -> Option<char> {
    let code = u32::from(character);
    if (0xff01..=0xff5e).contains(&code) {
        let mapped = code - 0xfee0;
        let mapped = u8::try_from(mapped).ok()?;
        return Some(char::from(mapped));
    }
    if character == '\u{3000}' || character == '\u{ff0e}' {
        return Some('.');
    }
    Some(character)
}

/// Whether `character` may be in an ASCII label of a host.
fn is_ascii_host(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '-' || character == '_'
}

/// Whether `character` may be in a label of a host that has other characters too.
fn is_host_character(character: char) -> bool {
    if character.is_control() || character == ' ' {
        return false;
    }
    !matches!(
        character,
        '/' | ':'
            | '@'
            | '?'
            | '#'
            | '%'
            | '['
            | ']'
            | '\\'
            | '<'
            | '>'
            | '"'
            | '{'
            | '}'
            | '|'
            | '^'
            | '`'
    )
}

/// The punycode form of the characters of one label that are not all ASCII (RFC 3492).
fn punycode(characters: &[char]) -> Option<String> {
    let mut output: Vec<char> = characters.iter().copied().filter(char::is_ascii).collect();
    let basic = output.len();
    if basic > 0 {
        output.push('-');
    }
    let mut handled = basic;
    let mut delta: u32 = 0;
    let mut bias = PUNYCODE_INITIAL_BIAS;
    let mut point = PUNYCODE_INITIAL_N;
    while handled < characters.len() {
        let next = characters
            .iter()
            .map(|character| u32::from(*character))
            .filter(|code| *code >= point)
            .min()?;
        let count = u32::try_from(handled + 1).ok()?;
        delta = delta.checked_add((next - point).checked_mul(count)?)?;
        point = next;
        for character in characters {
            let code = u32::from(*character);
            if code < point {
                delta = delta.checked_add(1)?;
            } else if code == point {
                encode_digits(delta, &mut output, bias);
                let phase = if handled == basic {
                    Phase::First
                } else {
                    Phase::Rest
                };
                bias = adapt(delta, count, phase);
                delta = 0;
                handled += 1;
            }
        }
        delta = delta.checked_add(1)?;
        point = point.checked_add(1)?;
    }
    Some(output.into_iter().collect())
}

/// Writes `value` as punycode digits with `bias`.
fn encode_digits(mut value: u32, output: &mut Vec<char>, bias: u32) {
    let mut threshold = PUNYCODE_BASE;
    loop {
        let floor = if threshold <= bias {
            PUNYCODE_MIN
        } else if threshold >= bias + PUNYCODE_MAX {
            PUNYCODE_MAX
        } else {
            threshold - bias
        };
        if value < floor {
            break;
        }
        let base = PUNYCODE_BASE - floor;
        let digit = floor + (value - floor) % base;
        push_digit(output, digit);
        value = (value - floor) / base;
        threshold += PUNYCODE_BASE;
    }
    push_digit(output, value);
}

/// Writes one punycode digit.
fn push_digit(output: &mut Vec<char>, digit: u32) {
    let value = if digit < 26 {
        b'a' + u8::try_from(digit).unwrap_or(0)
    } else {
        b'0' + u8::try_from(digit - 26).unwrap_or(0)
    };
    output.push(char::from(value));
}

/// The adapted bias of punycode after `delta` with `points` code points.
fn adapt(mut delta: u32, points: u32, phase: Phase) -> u32 {
    delta = match phase {
        Phase::First => delta / PUNYCODE_DAMP,
        Phase::Rest => delta / 2,
    };
    delta += delta / points;
    let mut bias = 0u32;
    while delta > ((PUNYCODE_BASE - PUNYCODE_MIN) * PUNYCODE_MAX) / 2 {
        delta /= PUNYCODE_BASE - PUNYCODE_MIN;
        bias += PUNYCODE_BASE;
    }
    bias + (PUNYCODE_BASE - PUNYCODE_MIN + 1) * delta / (delta + PUNYCODE_SKEW)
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

    // [PRG-16]
    #[test]
    fn urls_are_read_as_a_browser_reads_them() {
        let found = target("http://127.0.0.1:80/x\u{e9}?q=\u{e9}#x").ok();
        assert_eq!(
            found.map(|found| found.path),
            Some("/x%C3%A9?q=%C3%A9".to_owned())
        );
        let dots = target("http://127.0.0.1/../x/./y").ok();
        assert_eq!(dots.map(|found| found.path), Some("/x/y".to_owned()));
        let host = target("http://ｌｏｃａｌｈｏｓｔ:80/a").ok();
        assert_eq!(host.map(|found| found.host), Some("localhost".to_owned()));
        let name = target("http://bücher.example/a").ok();
        assert_eq!(
            name.map(|found| found.host),
            Some("xn--bcher-kva.example".to_owned())
        );
        let credentials = target("http://user:pass@127.0.0.1/a");
        assert!(matches!(credentials, Err(HttpProblem::NoAnswer(_))));
    }
}
