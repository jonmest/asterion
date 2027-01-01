//! The texts and values that many requests and answers of a server share.

use std::sync::OnceLock;

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use asterion_runtime_values::{bytes, text, values};
use hyper::header::HeaderValue;

use super::METHODS;

/// The names of headers that requests often have, which are the same text in every request.
const COMMON_NAMES: [&str; 54] = [
    "host",
    "user-agent",
    "accept",
    "accept-charset",
    "accept-encoding",
    "accept-language",
    "accept-ranges",
    "access-control-request-headers",
    "access-control-request-method",
    "age",
    "allow",
    "authorization",
    "cache-control",
    "connection",
    "content-disposition",
    "content-encoding",
    "content-language",
    "content-length",
    "content-range",
    "content-type",
    "cookie",
    "date",
    "etag",
    "expect",
    "forwarded",
    "if-match",
    "if-modified-since",
    "if-none-match",
    "if-range",
    "if-unmodified-since",
    "last-modified",
    "location",
    "origin",
    "pragma",
    "priority",
    "range",
    "referer",
    "sec-fetch-dest",
    "sec-fetch-mode",
    "sec-fetch-site",
    "sec-fetch-user",
    "server",
    "set-cookie",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "upgrade-insecure-requests",
    "vary",
    "via",
    "x-forwarded-for",
    "x-forwarded-proto",
    "x-real-ip",
    "x-request-id",
];

/// The values of headers that requests often have, and of common answers, as texts.
const COMMON_VALUES: [&str; 12] = [
    "*/*",
    "close",
    "keep-alive",
    "gzip, deflate, br",
    "gzip, deflate",
    "identity",
    "no-cache",
    "text/plain",
    "application/json",
    "text/html",
    "text/event-stream",
    "en-US,en;q=0.9",
];

/// The values that every request of a server can share, so that they are not made for each one.
/// They are static: never freed, and their counts never change.
pub(super) struct Shared {
    /// A `Method` of each variant.
    pub(super) methods: [u64; METHODS.len()],
    /// The empty body.
    pub(super) empty: u64,
    /// No parts of the path, which the program finds itself, and no headers.
    pub(super) nothing: u64,
    /// `None` for an optional object.
    pub(super) none: u64,
    /// `None` for an optional number.
    pub(super) none_number: u64,
    /// An empty text.
    pub(super) no_text: u64,
    /// The text of the root path.
    root: u64,
    /// The text of each of `COMMON_NAMES`.
    names: [u64; COMMON_NAMES.len()],
    /// The text of each of `COMMON_VALUES`.
    values: [u64; COMMON_VALUES.len()],
    /// A `Header` array that waits for added headers, before anything is added.
    pub(super) empty_added: u64,
}

/// The values that requests share, made once.
pub(super) fn shared() -> &'static Shared {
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
            root: made(text::new("/")),
            names: COMMON_NAMES.map(|name| made(text::new(name))),
            values: COMMON_VALUES.map(|value| made(text::new(value))),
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

/// The text of the value of a header, from its bytes, which may not be UTF-8.
fn value_text(value: &[u8]) -> u64 {
    if value.is_empty() {
        return shared().no_text;
    }
    match COMMON_VALUES
        .iter()
        .position(|common| common.as_bytes() == value)
    {
        Some(position) => shared()
            .values
            .get(position)
            .copied()
            .unwrap_or_else(|| text::from_bytes_lossy(value)),
        None => text::from_bytes_lossy(value),
    }
}

/// A `Header`.
pub(crate) fn header(name: &str, value: &[u8]) -> u64 {
    values::fields(0, &[name_text(name), value_text(value)], 0b11)
}

/// The empty bytes array that every empty body shares.
pub(crate) fn empty_bytes() -> u64 {
    shared().empty
}

/// The text of the URL of a request: the same text for the root path, which many requests have.
pub(crate) fn url_text(url: &str) -> u64 {
    if url == "/" {
        shared().root
    } else {
        text::new(url)
    }
}

/// A value of a header that answers often have, which is the same in every answer.
pub(crate) fn common_value(text: &[u8]) -> Option<HeaderValue> {
    let value = if text == b"text/plain; charset=utf-8" {
        HeaderValue::from_static("text/plain; charset=utf-8")
    } else if text == b"application/json" {
        HeaderValue::from_static("application/json")
    } else if text == b"text/html; charset=utf-8" {
        HeaderValue::from_static("text/html; charset=utf-8")
    } else if text == b"application/problem+json" {
        HeaderValue::from_static("application/problem+json")
    } else if text == b"text/event-stream" {
        HeaderValue::from_static("text/event-stream")
    } else if text == b"no-cache" {
        HeaderValue::from_static("no-cache")
    } else if text == b"no-store" {
        HeaderValue::from_static("no-store")
    } else if text == b"close" {
        HeaderValue::from_static("close")
    } else if text == b"identity" {
        HeaderValue::from_static("identity")
    } else if text == b"*/*" {
        HeaderValue::from_static("*/*")
    } else if text == b"bytes" {
        HeaderValue::from_static("bytes")
    } else if text == b"nosniff" {
        HeaderValue::from_static("nosniff")
    } else if text == b"SAMEORIGIN" {
        HeaderValue::from_static("SAMEORIGIN")
    } else if text == b"strict-origin-when-cross-origin" {
        HeaderValue::from_static("strict-origin-when-cross-origin")
    } else if text == b"keep-alive" {
        HeaderValue::from_static("keep-alive")
    } else {
        return None;
    };
    Some(value)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{header, shared, url_text, value_text};

    // [PRG-18]
    #[test]
    fn empty_values_and_the_root_url_are_shared() {
        let empty = header("x-empty", b"");
        let other = header("x-other", b"");
        assert_eq!(objects::field(empty, 1), objects::field(other, 1));
        assert_eq!(objects::field(empty, 1), shared().no_text);
        assert_eq!(url_text("/"), url_text("/"));
        objects::release(empty);
        objects::release(other);
    }

    // [PRG-18]
    #[test]
    fn a_value_that_is_not_utf8_is_replaced_directly_in_its_text() {
        let made = value_text(b"a\xffb");
        assert_eq!(
            asterion_runtime_values::text::bytes(made),
            "a\u{fffd}b".as_bytes()
        );
        objects::release(made);
    }
}
