//! The values of `std/net/http` that the runtime library reads and makes: methods, headers, requests,
//! answers, and what an operation holds open.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use asterion_abi::Kind;
use asterion_runtime_io::handles::Opened;
use asterion_runtime_io::notices::{self, Notices};
use asterion_runtime_objects::objects;
use asterion_runtime_values::bytes;
use asterion_runtime_values::{arrays, text, values};
use hyper::header::{HeaderMap, HeaderName, HeaderValue};

use crate::client::Limit;
use crate::server::arrived::Peer;

/// The names of the variants of `Method`, in the order of its declaration.
const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// The kind of an answer that says why there is no other one (RFC 9457).
pub(super) const PROBLEM: &str = "application/problem+json";

/// A header of an `HttpCall` in the form in which hyper takes it, with what is wrong if it cannot be sent.
pub(super) struct CallHeader {
    pub(super) name: Option<HeaderName>,
    pub(super) value: Option<HeaderValue>,
    /// Whether the value without spaces around it is `identity`, which says that the answer must not be encoded.
    pub(super) is_identity: bool,
}

impl CallHeader {
    /// Whether the name of this header is `wanted`, without regard to case.
    pub(super) fn is_named(&self, wanted: &str) -> bool {
        self.name
            .as_ref()
            .is_some_and(|name| name.as_str().eq_ignore_ascii_case(wanted))
    }
}

/// An `HttpCall` as Rust values.
pub(super) struct Call {
    pub(super) method: &'static str,
    pub(super) url: String,
    pub(super) headers: Vec<CallHeader>,
    pub(super) body: Vec<u8>,
    /// How long the answer may take, from now on.
    pub(super) limit: Limit,
    pub(super) follows_redirects: bool,
    /// The certificate that the client presents, and the roots that it trusts.
    pub(super) trust: Trust,
    pub(super) proxy: Option<String>,
}

/// What a client wants of TLS that is not the usual: the files of its certificate, and that of the roots that the
/// certificate of the server has to lead to.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Trust {
    pub(super) keys: Option<TlsKeys>,
    pub(super) roots: Option<String>,
}

/// The `HttpSettings` of a server.
pub(super) struct Settings {
    /// How many connections it has open at once.
    pub(super) most: usize,
    /// How long a connection may be open without a request.
    pub(super) idle: Duration,
    /// How long the requests that run may take to end when the server does.
    pub(super) ends_within: Duration,
    pub(super) tls: Option<Tls>,
    /// Where it says what goes on.
    pub(super) notices: Arc<Notices>,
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

/// An `HttpSettings` as Rust values.
pub(super) fn settings(settings: u64) -> Settings {
    let clients = clients(objects::field(settings, 4));
    let keys = some(objects::field(settings, 3)).map(tls_keys);
    Settings {
        most: usize::try_from(objects::field(settings, 0)).unwrap_or(usize::MAX),
        idle: Duration::from_millis(objects::field(settings, 1)),
        ends_within: Duration::from_millis(objects::field(settings, 2)),
        tls: keys.map(|keys| Tls { keys, clients }),
        notices: notices::of(objects::field(settings, 5)),
    }
}

/// What an `Option` of an object has in it.
fn some(option: u64) -> Option<u64> {
    values::object_in(option)
}

/// The keys of a server of gRPC, with what it asks of its clients, as Rust values.
#[cfg(feature = "tls")]
pub(super) fn tls(keys: u64, asked: u64) -> Tls {
    Tls {
        keys: tls_keys(keys),
        clients: clients(asked),
    }
}

/// A `ClientCertificates` as Rust values.
fn clients(clients: u64) -> Clients {
    let roots = || text::string(objects::field(clients, 0));
    match tag(clients) {
        1 => Clients::Optional(roots()),
        2 => Clients::Required(roots()),
        _ => Clients::NotAsked,
    }
}

/// A `Tls` as Rust values.
pub(super) fn tls_keys(keys: u64) -> TlsKeys {
    TlsKeys {
        certificate: text::string(objects::field(keys, 0)),
        key: text::string(objects::field(keys, 1)),
    }
}

/// The variant of an object.
fn tag(object: u64) -> u16 {
    objects::tag_of(object)
}

/// The tag of the `Method` with this name, if `Method` has it.
pub(super) fn method_tag(name: &str) -> Option<u16> {
    let position = METHODS.iter().position(|known| *known == name)?;
    u16::try_from(position).ok()
}

/// The name of a `Method`.
pub(super) fn method(method: u64) -> &'static str {
    METHODS
        .get(usize::from(tag(method)))
        .copied()
        .unwrap_or_default()
}

/// The headers of an `HttpCall` as hyper values, with a mark for each that cannot be sent.
fn call_headers(array: u64) -> Vec<CallHeader> {
    let length = arrays::length(array);
    (0..length)
        .map(|position| {
            let header = arrays::element(array, position);
            let name = HeaderName::from_bytes(text::bytes(objects::field(header, 0))).ok();
            let value = value_of(text::bytes(objects::field(header, 1)));
            let raw = text::as_str(objects::field(header, 1));
            CallHeader {
                name,
                value,
                is_identity: raw.trim().eq_ignore_ascii_case("identity"),
            }
        })
        .collect()
}

/// Each header in an array of `Header` as a name and value of hyper, in order, or `None` where one is not allowed.
#[cfg_attr(
    not(feature = "tls"),
    expect(dead_code, reason = "only TLS, and gRPC with it, reads header pairs")
)]
pub(super) fn header_pairs_of(array: u64) -> Vec<Option<(HeaderName, HeaderValue)>> {
    let length = arrays::length(array);
    (0..length)
        .map(|position| {
            let header = arrays::element(array, position);
            let name = HeaderName::from_bytes(text::bytes(objects::field(header, 0))).ok()?;
            Some((name, value_of(text::bytes(objects::field(header, 1)))?))
        })
        .collect()
}

/// Whether an array of `Header` has a header `content-type` that says that the answer is a stream of events.
pub(super) fn has_event_stream(array: u64) -> bool {
    let length = arrays::length(array);
    (0..length).any(|position| {
        let header = arrays::element(array, position);
        let name = text::bytes(objects::field(header, 0));
        name.eq_ignore_ascii_case(b"content-type")
            && text::as_str(objects::field(header, 1))
                .trim_start()
                .starts_with("text/event-stream")
    })
}

/// Adds the headers of an `HttpCall` to a map of hyper. Gives back `None` if ones that cannot be sent.
pub(super) fn into_call_map(list: &[CallHeader], map: &mut HeaderMap) -> Option<()> {
    for header in list {
        let (Some(name), Some(value)) = (&header.name, &header.value) else {
            return None;
        };
        map.append(name.clone(), value.clone());
    }
    Some(())
}

/// The value of a header without spaces around it. HTTP/1.1 leaves them out when it reads one, and for HTTP/2 a value with
/// them is a mistake, for which the other side can refuse all of it (RFC 9113, 8.2.1).
fn value_of(mut text: &[u8]) -> Option<HeaderValue> {
    while let [b' ' | b'\t', rest @ ..] | [rest @ .., b' ' | b'\t'] = text {
        text = rest;
    }
    HeaderValue::from_bytes(text).ok()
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
    /// No parts of the path, which the program finds itself, and no headers.
    nothing: u64,
    /// `None` for an optional object.
    none: u64,
    /// `None` for an optional number.
    none_number: u64,
    /// An empty text.
    no_text: u64,
    /// The text of each of `COMMON_NAMES`.
    names: [u64; COMMON_NAMES.len()],
    /// A `Header` array that waits for added headers, before anything is added.
    empty_added: u64,
}

/// The values that requests share, made once.
fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| {
        let made = |object: u64| {
            if object != 0 {
                objects::make_static(object);
            }
            object
        };
        let mut methods = [0; METHODS.len()];
        for (tag, method) in (0_u16..).zip(methods.iter_mut()) {
            *method = made(values::fields(tag, &[], 0));
        }
        let empty = made(bytes::array(&[]));
        let nothing = made(objects::new_array(0, Kind::Objects));
        Shared {
            methods,
            empty,
            nothing,
            none: made(text::none()),
            none_number: made(values::fields(1, &[], 0)),
            no_text: made(text::new("")),
            names: COMMON_NAMES.map(|name| made(text::new(name))),
            empty_added: made(values::fields(0, &[nothing], 0b1)),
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
pub(super) fn header(name: &str, value: &[u8]) -> u64 {
    let value = text::new(&String::from_utf8_lossy(value));
    values::fields(0, &[name_text(name), value], 0b11)
}

/// The empty bytes array that every empty body shares.
pub(super) fn empty_bytes() -> u64 {
    shared().empty
}

/// The array of `Header` of a map of hyper, in its order, after `first` if there is one.
pub(super) fn headers_of_map(map: &HeaderMap, first: Option<(&str, &str)>) -> u64 {
    if first.is_none() && map.is_empty() {
        return shared().nothing;
    }
    let extra = usize::from(first.is_some());
    let mut made = Vec::with_capacity(map.len() + extra);
    if let Some((name, value)) = first {
        made.push(header(name, value.as_bytes()));
    }
    for (name, value) in map {
        made.push(header(name.as_str(), value.as_bytes()));
    }
    values::object_array(&made)
}

/// What a request that arrived has besides its body.
pub(super) struct Came {
    pub(super) method: u16,
    /// A text, which the request takes.
    pub(super) url: u64,
    /// An array of `Header`, which the request takes.
    pub(super) headers: u64,
}

/// The `Request` of a request that arrived. Its method and its empty body, which the program reads, are shared by
/// all requests. The `Arrival` in it has what the server knows of the request (`Asked`), and ends its use with the last
/// reference to it.
pub(super) fn arrived_request(opened: Opened, came: &Came, peer: &Peer) -> u64 {
    let shared = shared();
    let method = match shared.methods.get(usize::from(came.method)) {
        Some(method) => *method,
        None => values::fields(came.method, &[], 0),
    };
    let certificate = match &peer.client {
        Some(_) => {
            objects::retain(peer.certificate);
            peer.certificate
        }
        None => shared.none,
    };
    objects::retain(peer.from_text);
    let added = values::fields(0, &[shared.empty_added], 0b1);
    let arrival = [
        opened.number,
        peer.from_text,
        certificate,
        shared.none_number,
        added,
        opened.held,
        // What the program read of the body before its function began.
        shared.none,
    ];
    let request = [
        method,
        came.url,
        came.headers,
        shared.empty,
        shared.nothing,
        shared.none,
        text::some_object(values::fields(0, &arrival, 0b111_1110)),
        // Whether only the head of the answer is wanted, which the program says.
        0,
    ];
    values::fields(0, &request, 0b111_1111)
}

/// The number of a `Request` that arrived, or 0 for one that a program made.
pub(super) fn number_of(request: u64) -> u64 {
    arrival_of(request).map_or(0, |arrival| objects::field(arrival, 0))
}

/// The `Arrival` of a `Request`, if a server gave it to the program.
pub(super) fn arrival_of(request: u64) -> Option<u64> {
    some(objects::field(request, ARRIVAL))
}

/// The fields of `Request` with its method, its URL, and what the server knows of it.
pub(super) const METHOD: u32 = 0;
pub(super) const URL: u32 = 1;
const ARRIVAL: u32 = 6;

/// An `HttpCall` as Rust values.
pub(super) fn call(call: u64) -> Call {
    let within = Duration::from_millis(objects::field(call, 4));
    let limit = if within.is_zero() {
        Limit::None
    } else if objects::field(call, 5) != 0 {
        Limit::Whole(within, Instant::now())
    } else {
        Limit::Each(within)
    };
    Call {
        method: method(objects::field(call, 0)),
        url: text::string(objects::field(call, 1)),
        headers: call_headers(objects::field(call, 2)),
        body: bytes::to_vec(objects::field(call, 3)),
        limit,
        follows_redirects: objects::field(call, 6) != 0,
        trust: Trust {
            keys: some(objects::field(call, 7)).map(tls_keys),
            roots: some(objects::field(call, 8)).map(text::string),
        },
        proxy: some(objects::field(call, 9)).map(text::string),
    }
}

/// Adds the headers of an array of `Header` to a map of hyper, without making Rust strings of
/// them. Gives back `None` if a name or a value is not allowed.
pub(super) fn into_map_of(array: u64, map: &mut HeaderMap) -> Option<()> {
    for position in 0..arrays::length(array) {
        let header = arrays::element(array, position);
        let name = HeaderName::from_bytes(text::bytes(objects::field(header, 0))).ok()?;
        let value = value_of(text::bytes(objects::field(header, 1)))?;
        map.append(name, value);
    }
    Some(())
}

/// An `HttpOpen` with the number and the `Held` of what is open, and the headers and the address that it takes.
fn open(opened: Opened, status: u16, headers: u64, address: u64) -> u64 {
    let Opened { number, held } = opened;
    let made = [number, u64::from(status), headers, address, held];
    values::fields(0, &made, 0b1_1100)
}

/// The address in an `HttpOpen`, as a text.
pub(super) fn address_of(open: u64) -> u64 {
    objects::field(open, 3)
}

/// An `HttpOpen` of a server.
pub(super) fn server(opened: Opened, address: &str) -> u64 {
    open(opened, 0, shared().nothing, text::new(address))
}

/// An `HttpOpen` of an answer that is read, with the array of `Header` that it has.
pub(super) fn incoming(opened: Opened, status: u16, headers: u64) -> u64 {
    open(opened, status, headers, shared().no_text)
}

/// An `HttpOpen` of a body that is written.
pub(super) fn outgoing(opened: Opened) -> u64 {
    let shared = shared();
    open(opened, 0, shared.nothing, shared.no_text)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use asterion_runtime_objects::objects;
    use asterion_runtime_values::{arrays, text, values};
    use hyper::header::{HeaderMap, HeaderName, HeaderValue};

    use super::{
        Came, Opened, arrived_request, empty_bytes, has_event_stream, header_pairs_of,
        headers_of_map, into_map_of, method, method_tag, number_of, value_of,
    };
    use crate::server::arrived::Peer;

    /// A header.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Header {
        name: String,
        value: String,
    }

    /// The headers in an array of `Header`.
    fn header_list(array: u64) -> Vec<Header> {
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
    fn headers(list: &[Header]) -> u64 {
        let made: Vec<u64> = list
            .iter()
            .map(|header| {
                let made = [text::new(&header.name), text::new(&header.value)];
                values::fields(0, &made, 0b11)
            })
            .collect();
        values::object_array(&made)
    }

    fn arrived(number: u64, url: &str, headers: u64) -> u64 {
        let peer = Peer::new(Arc::from("127.0.0.1:4"), None);
        let came = Came {
            method: 4,
            url: text::new(url),
            headers,
        };
        let held = values::fields(0, &[number], 0);
        arrived_request(Opened { number, held }, &came, &peer)
    }

    // [PRG-16], [PRG-18]
    #[test]
    fn a_value_is_sent_without_spaces_around_it() {
        let sent = |text: &str| value_of(text.as_bytes()).map(|value| value.as_bytes().to_vec());
        assert_eq!(sent(" \ta b\t "), Some(b"a b".to_vec()));
        assert_eq!(sent("  "), Some(Vec::new()));
        assert_eq!(sent(" a\n "), None);
    }

    // [PRG-18]
    #[test]
    fn requests_of_a_server_share_their_method_body_and_common_names() {
        let mut map = HeaderMap::new();
        map.append("accept", HeaderValue::from_static("*/*"));
        map.append("x-mine", HeaderValue::from_static("1"));
        let first = arrived(7, "/a", headers_of_map(&map, Some(("host", "h"))));
        let second = arrived(8, "/b", headers_of_map(&map, None));
        assert_eq!((number_of(first), number_of(second)), (7, 8));
        assert_eq!(method(objects::field(first, 0)), "PATCH");
        assert_eq!(method_tag("TRACE"), None);
        let found = header_list(objects::field(first, 2));
        let names: Vec<&str> = found.iter().map(|header| header.name.as_str()).collect();
        assert_eq!(names, ["host", "accept", "x-mine"]);
        let accept = |request: u64, place: u64| {
            let headers = objects::field(request, 2);
            objects::field(objects::element(headers, place), 0)
        };
        assert_eq!(accept(first, 1), accept(second, 0));
        assert_eq!(objects::field(first, 0), objects::field(second, 0));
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

    // [PRG-16]
    #[test]
    fn headers_of_an_array_go_into_hyper_without_making_strings() {
        let list = headers(&[
            Header {
                name: "x-a".to_owned(),
                value: " 1\t".to_owned(),
            },
            Header {
                name: "x-b".to_owned(),
                value: "2".to_owned(),
            },
        ]);
        let pairs = header_pairs_of(list);
        let names: Vec<&str> = pairs
            .iter()
            .filter_map(|pair| pair.as_ref().map(|(name, _)| name.as_str()))
            .collect();
        assert_eq!(names, ["x-a", "x-b"]);
        let values: Vec<&[u8]> = pairs
            .iter()
            .filter_map(|pair| pair.as_ref().map(|(_, value)| value.as_bytes()))
            .collect();
        assert_eq!(values, [&b"1"[..], &b"2"[..]]);
        let wrong = headers(&[Header {
            name: "a b".to_owned(),
            value: "1".to_owned(),
        }]);
        assert!(header_pairs_of(wrong).first().is_some_and(Option::is_none));
        objects::release(list);
        objects::release(wrong);
    }

    // [PRG-18]
    #[test]
    fn event_streams_are_found_in_an_array_without_making_strings() {
        let reply = |name: &str, value: &str| {
            headers_of_map(
                &{
                    let mut map = HeaderMap::new();
                    map.append(
                        HeaderName::from_bytes(name.as_bytes()).unwrap(),
                        HeaderValue::from_str(value).unwrap(),
                    );
                    map
                },
                None,
            )
        };
        assert!(has_event_stream(reply(
            "Content-Type",
            " text/event-stream; charset=utf-8"
        )));
        assert!(!has_event_stream(reply("content-type", "text/plain")));
        let empty = headers_of_map(&HeaderMap::new(), None);
        assert!(!has_event_stream(empty));
        for array in [
            reply("Content-Type", "text/event-stream"),
            reply("content-type", "text/plain"),
            empty,
        ] {
            objects::release(array);
        }
    }

    // [PRG-18]
    #[test]
    fn empty_bodies_share_their_empty_array() {
        let first = empty_bytes();
        assert_eq!(first, empty_bytes());
        assert_eq!(objects::count(first), asterion_abi::STATIC);
    }

    // [PRG-18]
    #[test]
    fn requests_of_one_connection_share_the_texts_of_its_address_and_certificate() {
        let peer = Peer::new(Arc::from("127.0.0.1:4"), Some("ada".to_owned()));
        let make = |number: u64| {
            let came = Came {
                method: 0,
                url: text::new("/"),
                headers: headers_of_map(&HeaderMap::new(), None),
            };
            let held = values::fields(0, &[number], 0);
            arrived_request(Opened { number, held }, &came, &peer)
        };
        let first = make(1);
        let second = make(2);
        let field = |request: u64, position: u32| {
            let arrival = super::arrival_of(request).unwrap();
            objects::field(arrival, position)
        };
        assert_eq!(field(first, 1), field(second, 1));
        assert_eq!(field(first, 2), field(second, 2));
        objects::release(first);
        objects::release(second);
    }

    // [PRG-18]
    #[test]
    fn requests_of_a_server_share_the_record_of_added_headers() {
        let first = arrived(1, "/a", headers_of_map(&HeaderMap::new(), None));
        let second = arrived(2, "/b", headers_of_map(&HeaderMap::new(), None));
        let added = |request: u64| {
            let arrival = super::arrival_of(request).unwrap();
            let cell = objects::field(arrival, 4);
            objects::field(cell, 0)
        };
        assert_eq!(added(first), added(second));
        assert_eq!(objects::count(added(first)), asterion_abi::STATIC);
        objects::release(first);
        objects::release(second);
    }
}
