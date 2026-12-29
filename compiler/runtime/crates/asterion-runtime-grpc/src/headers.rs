//! What a program says beside its messages: the headers of a call and of its answer, and those at the end.

use asterion_runtime_http::shared;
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

/// The headers in an array of `Header` for a call. `None` if one of them cannot be sent.
pub(crate) fn of_call(array: u64) -> Option<HeaderMap> {
    let pairs: Option<Vec<_>> = shared::header_pairs(array).into_iter().collect();
    Some(map_of(pairs?))
}

/// The headers in an array of `Header` for an answer, without those that cannot be sent.
pub(crate) fn of_answer(array: u64) -> HeaderMap {
    map_of(shared::header_pairs(array).into_iter().flatten())
}

fn map_of(pairs: impl IntoIterator<Item = (HeaderName, HeaderValue)>) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        if !is_of_the_way(&name) {
            map.append(name, value);
        }
    }
    map
}

/// Adds headers to those that are there, also under the same names.
pub(crate) fn add(to: &mut HeaderMap, more: &HeaderMap) {
    for (name, value) in more {
        to.append(name, value.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(name: &'static str, value: &'static str) -> (HeaderName, HeaderValue) {
        (
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        )
    }

    // [PRG-75]
    #[test]
    fn what_belongs_to_a_connection_is_left_out_and_the_rest_is_added() {
        let mut all = map_of([
            pair("te", "trailers"),
            pair("a", "1"),
            pair("upgrade", "h2c"),
        ]);
        add(&mut all, &map_of([pair("a", "2"), pair("b", "3")]));
        let there: Vec<_> = all
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_bytes()))
            .collect();
        assert_eq!(there, [("a", &b"1"[..]), ("a", b"2"), ("b", b"3")]);
    }
}
