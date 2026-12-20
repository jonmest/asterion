//! The values of `std/http` that the runtime library reads and makes: methods, headers, requests,
//! responses, servers, streams, and writers.

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::bytes;
use asterion_runtime_values::{arrays, text, values};
use hyper::header::{HeaderMap, HeaderName, HeaderValue};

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

/// A `Request`.
pub(super) fn request(method: u16, url: &str, headers: &[Header], body: &[u8]) -> u64 {
    let method = values::fields(method, &[], 0);
    let made = [
        method,
        text::new(url),
        self::headers(headers),
        bytes::array(body),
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
    }
}

/// A `Response` as its status, its headers, and its body.
pub(super) fn response_of(response: u64) -> (u64, Vec<Header>, Vec<u8>) {
    let status = objects::field(response, 0);
    let headers = header_list(objects::field(response, 1));
    (status, headers, bytes::to_vec(objects::field(response, 2)))
}

/// A `Server` or another value of a number and an address.
pub(super) fn numbered(number: u64, address: &str) -> u64 {
    values::fields(0, &[number, text::new(address)], 0b10)
}

/// An `Asked`.
pub(super) fn asked(number: u64, request: u64, from: &str) -> u64 {
    values::fields(0, &[number, request, text::new(from)], 0b110)
}

/// A `Stream`.
pub(super) fn stream(number: u64, status: u16, list: &[Header]) -> u64 {
    values::fields(0, &[number, u64::from(status), headers(list)], 0b100)
}

/// A `Writer`.
pub(super) fn writer(number: u64) -> u64 {
    values::fields(0, &[number], 0)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{Header, header_list, method_tag, request, request_of};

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
}
