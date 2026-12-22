//! The values of `std/http` that the runtime library reads and makes: methods, headers, requests,
//! responses, servers, streams, and writers.

use std::sync::OnceLock;

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::bytes;
use asterion_runtime_values::{arrays, text, values};
use hyper::header::{HeaderMap, HeaderName, HeaderValue};

use crate::server::arrived::{Bodies, Peer};

/// The names of the variants of `Method`, in the order of its declaration.
const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// A header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Header {
    pub(super) name: String,
    pub(super) value: String,
}

/// A request as Rust values.
pub(super) struct Request {
    pub(super) method: &'static str,
    pub(super) url: String,
    pub(super) headers: Vec<Header>,
    pub(super) body: Vec<u8>,
    pub(super) follows_redirects: bool,
}

/// The settings of a server.
pub(super) struct Settings {
    /// How many connections it has open at once.
    pub(super) connections: usize,
    pub(super) bodies: Bodies,
    pub(super) tls: Option<Tls>,
}

/// How a server speaks TLS.
#[derive(Clone)]
#[cfg_attr(
    not(feature = "tls"),
    expect(dead_code, reason = "a server without TLS reads no keys")
)]
pub(super) struct Tls {
    pub(super) keys: TlsKeys,
    pub(super) clients: Clients,
}

/// The paths of a certificate and its key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TlsKeys {
    pub(super) certificate: String,
    pub(super) key: String,
}

/// Whether a server asks its clients for certificates, with the path of the roots of these.
#[derive(Clone)]
#[cfg_attr(
    not(feature = "tls"),
    expect(dead_code, reason = "a server without TLS asks nobody")
)]
pub(super) enum Clients {
    NotAsked,
    Optional(String),
    Required(String),
}

#[cfg(feature = "tls")]
impl Clients {
    /// The path of the roots of the certificates.
    pub(super) fn roots(&self) -> Option<&str> {
        match self {
            Clients::NotAsked => None,
            Clients::Optional(roots) | Clients::Required(roots) => Some(roots),
        }
    }
}

/// A `Settings` as Rust values.
pub(super) fn settings(settings: u64) -> Settings {
    let bodies = if objects::field(settings, 1) == 0 {
        Bodies::Whole
    } else {
        Bodies::InParts
    };
    let tls = objects::field(settings, 2);
    Settings {
        connections: usize::try_from(objects::field(settings, 0)).unwrap_or(usize::MAX),
        bodies,
        tls: (tag(tls) == 0).then(|| self::tls(objects::field(tls, 0))),
    }
}

/// A `Tls` as Rust values.
pub(super) fn tls(tls: u64) -> Tls {
    Tls {
        keys: tls_keys(objects::field(tls, 0)),
        clients: clients(objects::field(tls, 1)),
    }
}

/// A `Clients` as Rust values.
fn clients(clients: u64) -> Clients {
    let roots = || text::string(objects::field(clients, 0));
    match tag(clients) {
        1 => Clients::Optional(roots()),
        2 => Clients::Required(roots()),
        _ => Clients::NotAsked,
    }
}

/// How a server with the keys of a `TlsKeys` speaks TLS that does not ask for certificates.
pub(super) fn tls_without_clients(keys: u64) -> Tls {
    Tls {
        keys: tls_keys(keys),
        clients: Clients::NotAsked,
    }
}

/// A `TlsKeys` as Rust values.
pub(super) fn tls_keys(keys: u64) -> TlsKeys {
    TlsKeys {
        certificate: text::string(objects::field(keys, 0)),
        key: text::string(objects::field(keys, 1)),
    }
}

/// The variant of an object.
fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.tag)
}

/// The tag of the `Method` with this name, if `Method` has it.
pub(super) fn method_tag(name: &str) -> Option<u16> {
    let position = METHODS.iter().position(|known| *known == name)?;
    u16::try_from(position).ok()
}

/// The headers in an array of `Header`.
pub(super) fn header_list(array: u64) -> Vec<Header> {
    let length = arrays::length(array);
    (0..length)
        .map(|position| {
            let header = arrays::element(array, position);
            Header {
                name: text::string(objects::field(header, 0)),
                value: text::string(objects::field(header, 1)),
            }
        })
        .collect()
}

/// An array of `Header`.
pub(super) fn headers(list: &[Header]) -> u64 {
    let made: Vec<u64> = list
        .iter()
        .map(|header| {
            let made = [text::new(&header.name), text::new(&header.value)];
            values::fields(0, &made, 0b11)
        })
        .collect();
    values::object_array(&made)
}

/// The headers of hyper as a list, in their order.
pub(super) fn from_map(map: &HeaderMap) -> Vec<Header> {
    map.iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            Header {
                name: name.as_str().to_owned(),
                value,
            }
        })
        .collect()
}

/// Adds headers to a map of hyper. Gives back `None` if a name or a value is not allowed.
pub(super) fn into_map(list: &[Header], map: &mut HeaderMap) -> Option<()> {
    for header in list {
        let name = HeaderName::from_bytes(header.name.as_bytes()).ok()?;
        map.append(name, HeaderValue::from_str(&header.value).ok()?);
    }
    Some(())
}

/// The names of headers that requests often have, which are the same text in every request.
const COMMON_NAMES: [&str; 20] = [
    "host",
    "user-agent",
    "accept",
    "accept-encoding",
    "accept-language",
    "connection",
    "content-type",
    "content-length",
    "cookie",
    "referer",
    "origin",
    "authorization",
    "cache-control",
    "if-none-match",
    "if-modified-since",
    "x-request-id",
    "x-forwarded-for",
    "upgrade-insecure-requests",
    "sec-fetch-mode",
    "transfer-encoding",
];

/// The values that every request of a server can share, so that they are not made for each one.
/// They are static: never freed, and their counts never change.
struct Shared {
    /// A `Method` of each variant.
    methods: [u64; METHODS.len()],
    /// The empty body.
    empty: u64,
    /// `None`, for a client without a name.
    none: u64,
    /// The text of each of `COMMON_NAMES`.
    names: [u64; COMMON_NAMES.len()],
}

/// The values that requests share, made once.
fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| {
        let made = |object: u64| {
            objects::make_static(object);
            object
        };
        let mut methods = [0; METHODS.len()];
        for (tag, method) in (0_u16..).zip(methods.iter_mut()) {
            *method = made(values::fields(tag, &[], 0));
        }
        Shared {
            methods,
            empty: made(bytes::array(&[])),
            none: made(text::none()),
            names: COMMON_NAMES.map(|name| made(text::new(name))),
        }
    })
}

/// The text of the name of a header: the same text for a common one.
fn name_text(name: &str) -> u64 {
    match COMMON_NAMES.iter().position(|common| *common == name) {
        Some(position) => shared()
            .names
            .get(position)
            .copied()
            .unwrap_or_else(|| text::new(name)),
        None => text::new(name),
    }
}

/// A `Header`.
fn header(name: &str, value: &[u8]) -> u64 {
    let value = text::new(&String::from_utf8_lossy(value));
    values::fields(0, &[name_text(name), value], 0b11)
}

/// The array of `Header` of a map of hyper, in its order, after `first` if there is one.
pub(super) fn headers_of_map(map: &HeaderMap, first: Option<(&str, &str)>) -> u64 {
    let mut made = Vec::with_capacity(map.len() + 1);
    if let Some((name, value)) = first {
        made.push(header(name, value.as_bytes()));
    }
    for (name, value) in map {
        made.push(header(name.as_str(), value.as_bytes()));
    }
    values::object_array(&made)
}

/// A `Request` of a server, which takes `headers`. Its method and an empty body are shared by all
/// requests.
pub(super) fn arrived_request(method: u16, url: &str, headers: u64, body: &[u8]) -> u64 {
    let shared = shared();
    let method = match shared.methods.get(usize::from(method)) {
        Some(method) => *method,
        None => values::fields(method, &[], 0),
    };
    let body = if body.is_empty() {
        shared.empty
    } else {
        bytes::array(body)
    };
    let follows = u64::from(true);
    values::fields(0, &[method, text::new(url), headers, body, follows], 0b1111)
}

/// A `Request` of Rust values, as a client sends it.
#[cfg(test)]
pub(super) fn request(method: u16, url: &str, headers: &[Header], body: &[u8]) -> u64 {
    let method = values::fields(method, &[], 0);
    let made = [
        method,
        text::new(url),
        self::headers(headers),
        bytes::array(body),
        u64::from(true),
    ];
    values::fields(0, &made, 0b1111)
}

/// A `Request` as Rust values.
pub(super) fn request_of(request: u64) -> Request {
    let method = objects::field(request, 0);
    let position = usize::from(tag(method));
    Request {
        method: METHODS.get(position).copied().unwrap_or("GET"),
        url: text::string(objects::field(request, 1)),
        headers: header_list(objects::field(request, 2)),
        body: bytes::to_vec(objects::field(request, 3)),
        follows_redirects: objects::field(request, 4) != 0,
    }
}

/// Adds the headers of an array of `Header` to a map of hyper, without making Rust strings of
/// them. Gives back `None` if a name or a value is not allowed.
pub(super) fn into_map_of(array: u64, map: &mut HeaderMap) -> Option<()> {
    for position in 0..arrays::length(array) {
        let header = arrays::element(array, position);
        let name = HeaderName::from_bytes(text::bytes(objects::field(header, 0))).ok()?;
        let value = HeaderValue::from_bytes(text::bytes(objects::field(header, 1))).ok()?;
        map.append(name, value);
    }
    Some(())
}

/// A `Server`.
pub(super) fn server(number: u64, address: &str) -> u64 {
    let held = handles::held(Handle::Server, number);
    values::fields(0, &[number, text::new(address), held], 0b110)
}

/// An `Asked`.
pub(super) fn asked(number: u64, request: u64, peer: &Peer) -> u64 {
    let client = match &peer.client {
        Some(name) => text::some_object(text::new(name)),
        None => shared().none,
    };
    let held = handles::held(Handle::Asked, number);
    values::fields(
        0,
        &[number, request, text::new(&peer.from), client, held],
        0b11110,
    )
}

/// A `Stream`.
pub(super) fn stream(number: u64, status: u16, list: &[Header]) -> u64 {
    let held = handles::held(Handle::Stream, number);
    let made = [number, u64::from(status), headers(list), held];
    values::fields(0, &made, 0b1100)
}

/// A `Writer`.
pub(super) fn writer(number: u64) -> u64 {
    let held = handles::held(Handle::Writer, number);
    values::fields(0, &[number, held], 0b10)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use hyper::header::{HeaderMap, HeaderValue};

    use super::{
        Header, arrived_request, header_list, headers, headers_of_map, into_map_of, method_tag,
        request, request_of,
    };

    #[test]
    fn requests_go_into_values_and_come_back() {
        let headers = [Header {
            name: "a".to_owned(),
            value: "1".to_owned(),
        }];
        let made = request(4, "/x", &headers, &[7]);
        let read = request_of(made);
        assert_eq!(read.method, "PATCH");
        assert_eq!((read.url.as_str(), read.body), ("/x", vec![7]));
        assert_eq!(header_list(objects::field(made, 2)), headers.to_vec());
        assert_eq!(method_tag("TRACE"), None);
        objects::release(made);
    }

    // [PRG-18]
    #[test]
    fn requests_of_a_server_share_their_method_body_and_common_names() {
        let mut map = HeaderMap::new();
        map.append("accept", HeaderValue::from_static("*/*"));
        map.append("x-mine", HeaderValue::from_static("1"));
        let read = |made: u64| {
            let headers = header_list(objects::field(made, 2));
            let shared = objects::field(objects::field(objects::field(made, 2), 1), 0);
            (request_of(made), headers, shared)
        };
        let first = arrived_request(0, "/a", headers_of_map(&map, Some(("host", "h"))), &[]);
        let second = arrived_request(0, "/b", headers_of_map(&map, None), &[1]);
        let (request, headers, accept) = read(first);
        assert_eq!((request.method, request.url.as_str()), ("GET", "/a"));
        assert!(request.body.is_empty());
        let names: Vec<&str> = headers.iter().map(|header| header.name.as_str()).collect();
        assert_eq!(names, ["host", "accept", "x-mine"]);
        let (request, headers, _) = read(second);
        assert_eq!((request.body, headers.len()), (vec![1], 2));
        let accept_of_second = objects::field(objects::field(objects::field(second, 2), 0), 0);
        assert_eq!(accept, accept_of_second);
        assert_eq!(objects::field(first, 0), objects::field(second, 0));
        objects::release(first);
        objects::release(second);
    }

    // [PRG-18]
    #[test]
    fn the_headers_of_an_answer_go_into_the_map_of_hyper_as_they_are() {
        let header = |name: &str, value: &str| Header {
            name: name.to_owned(),
            value: value.to_owned(),
        };
        let list = headers(&[header("content-type", "text/plain"), header("x-a", "1")]);
        let mut map = HeaderMap::new();
        assert_eq!(into_map_of(list, &mut map), Some(()));
        assert_eq!(
            map.get("content-type").map(HeaderValue::as_bytes),
            Some(&b"text/plain"[..])
        );
        assert_eq!(map.len(), 2);
        let wrong = headers(&[header("a b", "1")]);
        assert_eq!(into_map_of(wrong, &mut HeaderMap::new()), None);
        objects::release(list);
        objects::release(wrong);
    }
}
