//! What a program says beside its messages: the headers of a call and of its answer, and those at the end.

use asterion_runtime_objects::objects;
use asterion_runtime_values::{arrays, text};
use http::HeaderMap;
use http::header::{HeaderName, HeaderValue};

/// Headers of a connection, and the length of a body, whose messages have lengths of their own. HTTP/2 allows none of the
/// first, and breaks off a call that has one, although a program that passes on what somebody else said has them easily:
/// each caller says `te`.
const OF_THE_WAY: [&str; 7] = [
    "connection",
    "content-length",
    "keep-alive",
    "proxy-connection",
    "te",
    "transfer-encoding",
    "upgrade",
];

fn is_of_the_way(name: &HeaderName) -> bool {
    OF_THE_WAY.contains(&name.as_str())
}

/// A header of an array as `http` has it, without spaces around its value.
fn pair_of(header: u64) -> Option<(HeaderName, HeaderValue)> {
    let name = HeaderName::from_bytes(text::bytes(objects::field(header, 0))).ok()?;
    let value = value_of(text::bytes(objects::field(header, 1)))?;
    Some((name, value))
}

/// A header value without spaces around it. HTTP/1.1 leaves them out when it reads one, and for HTTP/2 a value with
/// them is a mistake, for which the other side can refuse all of it (RFC 9113, 8.2.1).
fn value_of(mut value: &[u8]) -> Option<HeaderValue> {
    while let [b' ' | b'\t', rest @ ..] | [rest @ .., b' ' | b'\t'] = value {
        value = rest;
    }
    HeaderValue::from_bytes(value).ok()
}

/// The headers in an array of `Header` for a call. `None` if one of them cannot be sent.
pub(crate) fn of_call(array: u64) -> Option<HeaderMap> {
    let length = arrays::length(array);
    let mut map = HeaderMap::with_capacity(room_for(length));
    for position in 0..length {
        let header = arrays::element(array, position);
        let (name, value) = pair_of(header)?;
        if !is_of_the_way(&name) {
            map.append(name, value);
        }
    }
    Some(map)
}

/// The headers in an array of `Header` for an answer, without those that cannot be sent.
pub(crate) fn of_answer(array: u64) -> HeaderMap {
    let length = arrays::length(array);
    let mut map = HeaderMap::with_capacity(room_for(length));
    add_of(&mut map, array);
    map
}

/// Adds the headers of an array to a map, without those that cannot be sent.
pub(crate) fn add_of(to: &mut HeaderMap, array: u64) {
    for position in 0..arrays::length(array) {
        let header = arrays::element(array, position);
        let Some((name, value)) = pair_of(header) else {
            continue;
        };
        if !is_of_the_way(&name) {
            to.append(name, value);
        }
    }
}

/// Room for the headers of an array, with a small limit: a program can pass any length.
fn room_for(length: u64) -> usize {
    usize::try_from(length).unwrap_or(usize::MAX).min(16)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::{text, values};
    use http::HeaderMap;

    use super::{add_of, of_answer, of_call};

    fn header(name: &str, value: &str) -> u64 {
        values::fields(0, &[text::new(name), text::new(value)], 0b11)
    }

    fn headers(pairs: &[(&str, &str)]) -> u64 {
        let made: Vec<u64> = pairs
            .iter()
            .map(|(name, value)| header(name, value))
            .collect();
        values::object_array(&made)
    }

    fn shown(map: &HeaderMap) -> Vec<(&str, &[u8])> {
        map.iter()
            .map(|(name, value)| (name.as_str(), value.as_bytes()))
            .collect()
    }

    // [PRG-75]
    #[test]
    fn what_belongs_to_a_connection_is_left_out_and_the_rest_is_added() {
        let first = headers(&[("te", "trailers"), ("a", "1"), ("upgrade", "h2c")]);
        let mut all = of_answer(first);
        objects::release(first);
        let more = headers(&[("a", "2"), ("b", "3")]);
        add_of(&mut all, more);
        objects::release(more);
        assert_eq!(shown(&all), [("a", &b"1"[..]), ("a", b"2"), ("b", b"3")]);
    }

    // [PRG-75]
    #[test]
    fn a_value_loses_the_spaces_at_its_ends_and_a_bad_header_is_refused_or_left_out() {
        let spaced = headers(&[("x-a", " 1\t")]);
        let read = of_call(spaced).expect("a valid header");
        objects::release(spaced);
        assert_eq!(shown(&read), [("x-a", &b"1"[..])]);
        let wrong = headers(&[("x-a", "1"), ("a b", "2")]);
        assert!(of_call(wrong).is_none());
        let answer = of_answer(wrong);
        objects::release(wrong);
        assert_eq!(shown(&answer), [("x-a", &b"1"[..])]);
    }
}
