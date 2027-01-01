//! The status with which a call ends, and what stands for one when HTTP/2 or the connection ends it.

use std::borrow::Cow;

use http::{HeaderMap, HeaderValue, StatusCode};

/// How a call ended.
#[derive(Debug, Clone, Default)]
pub(crate) struct Status {
    /// The number of gRPC, where 0 is a call that worked.
    pub(crate) code: u32,
    pub(crate) message: Cow<'static, str>,
    /// The headers at the end, without those that say the status.
    pub(crate) trailers: HeaderMap,
    /// Whether the server did not begin the call, so that making it again does no more than making it once.
    pub(crate) repeatable: bool,
}

pub(crate) const CANCELLED: u32 = 1;
const UNKNOWN: u32 = 2;
pub(crate) const INVALID_ARGUMENT: u32 = 3;
pub(crate) const DEADLINE_EXCEEDED: u32 = 4;
const PERMISSION_DENIED: u32 = 7;
pub(crate) const RESOURCE_EXHAUSTED: u32 = 8;
const FAILED_PRECONDITION: u32 = 9;
pub(crate) const UNIMPLEMENTED: u32 = 12;
pub(crate) const INTERNAL: u32 = 13;
pub(crate) const UNAVAILABLE: u32 = 14;
const UNAUTHENTICATED: u32 = 16;

/// The names of the headers that say the status.
pub(crate) const CODE: &str = "grpc-status";
pub(crate) const MESSAGE: &str = "grpc-message";

impl Status {
    pub(crate) fn new(code: u32, message: impl Into<Cow<'static, str>>) -> Status {
        Status {
            code,
            message: message.into(),
            trailers: HeaderMap::new(),
            repeatable: false,
        }
    }

    /// The status of a call that no server began.
    pub(crate) fn never_begun(self) -> Status {
        Status {
            repeatable: true,
            ..self
        }
    }

    /// The status of a call whose time is up.
    pub(crate) fn late() -> Status {
        Status::new(
            DEADLINE_EXCEEDED,
            "the call took longer than its time limit",
        )
    }

    /// The status of a call whose use the program ended.
    pub(crate) fn over() -> Status {
        Status::new(CANCELLED, "the call was ended")
    }

    /// The failure of a second loop through the messages of a call.
    pub(crate) fn read_before() -> Status {
        let text = "the messages of this call were already read: they can be read only once, so \
                    keep them in an array if you need them twice";
        Status::new(FAILED_PRECONDITION, text)
    }

    /// The status for the end of a stream or a connection of HTTP/2.
    pub(crate) fn of_h2(error: &h2::Error) -> Status {
        let code = match error.reason() {
            Some(h2::Reason::CANCEL) => CANCELLED,
            Some(h2::Reason::ENHANCE_YOUR_CALM) => RESOURCE_EXHAUSTED,
            Some(h2::Reason::INADEQUATE_SECURITY) => PERMISSION_DENIED,
            Some(reason) if reason != h2::Reason::REFUSED_STREAM && !error.is_go_away() => INTERNAL,
            // The connection broke, or the server did not begin the call, which it says with this reason.
            Some(_) | None => UNAVAILABLE,
        };
        if error.is_reset() && error.reason() == Some(h2::Reason::REFUSED_STREAM) {
            Status::new(code, "the server does not accept calls now").never_begun()
        } else {
            Status::new(
                code,
                format!("the connection was lost during the call: {error}"),
            )
        }
    }

    /// The status that the last headers of a call say. Without one, `http` stands for it, which is
    /// the status of an answer that is not of gRPC, such as one of a proxy.
    pub(crate) fn of_trailers(mut trailers: HeaderMap, http: StatusCode) -> Status {
        let code = trailers.remove(CODE);
        let code = code.and_then(|code| code.to_str().ok()?.parse().ok());
        let message = trailers.remove(MESSAGE);
        let message = message.map(|message| unescaped(message.as_bytes()));
        // An answer without a message has only one group of headers, and these say nothing of its end.
        for name in ["content-type", "grpc-accept-encoding", "grpc-encoding"] {
            trailers.remove(name);
        }
        match code {
            Some(code) => Status {
                code,
                message: message_of(message),
                trailers,
                repeatable: false,
            },
            None => Status {
                trailers,
                ..Status::of_http(http)
            },
        }
    }

    /// The status that the last headers of a call say, keeping the rest in a map of their own without
    /// cloning those that say the status or belong to the protocol.
    pub(crate) fn of_trailers_filtered(headers: &HeaderMap, http: StatusCode) -> Status {
        let code = headers
            .get(CODE)
            .and_then(|code| code.to_str().ok()?.parse().ok());
        let message = headers
            .get(MESSAGE)
            .map(|message| unescaped(message.as_bytes()));
        let mut trailers = HeaderMap::new();
        for (name, value) in headers {
            if !matches!(
                name.as_str(),
                CODE | MESSAGE | "content-type" | "grpc-accept-encoding" | "grpc-encoding"
            ) {
                trailers.append(name.clone(), value.clone());
            }
        }
        match code {
            Some(code) => Status {
                code,
                message: message_of(message),
                trailers,
                repeatable: false,
            },
            None => Status {
                trailers,
                ..Status::of_http(http)
            },
        }
    }

    /// The status that the first and only headers of an answer say, without any headers after it.
    pub(crate) fn of_answer(headers: &HeaderMap, http: StatusCode) -> Status {
        let code = headers
            .get(CODE)
            .and_then(|code| code.to_str().ok()?.parse().ok());
        let message = headers
            .get(MESSAGE)
            .map(|message| unescaped(message.as_bytes()));
        match code {
            Some(code) => Status {
                code,
                message: message_of(message),
                trailers: HeaderMap::new(),
                repeatable: false,
            },
            None => Status::of_http(http),
        }
    }

    /// Whether headers say only the status, so that none stay after one reads it.
    pub(crate) fn only_headers(headers: &HeaderMap) -> bool {
        headers.keys().all(|name| {
            matches!(
                name.as_str(),
                CODE | MESSAGE | "content-type" | "grpc-accept-encoding" | "grpc-encoding"
            )
        })
    }

    /// The status for an answer that is not of gRPC.
    pub(crate) fn of_http(http: StatusCode) -> Status {
        let code = match http.as_u16() {
            400 => INTERNAL,
            401 => UNAUTHENTICATED,
            403 => PERMISSION_DENIED,
            404 => UNIMPLEMENTED,
            429 | 502..=504 => UNAVAILABLE,
            _ => UNKNOWN,
        };
        let message = if http == StatusCode::OK {
            Cow::Borrowed("the server ended the call without a status")
        } else {
            Cow::Owned(format!(
                "the server answered with the status {http} of HTTP"
            ))
        };
        let status = Status::new(code, message);
        if http == StatusCode::TOO_MANY_REQUESTS {
            status.never_begun()
        } else {
            status
        }
    }
}

/// A message from headers, or none.
fn message_of(message: Option<String>) -> Cow<'static, str> {
    match message {
        Some(message) => Cow::Owned(message),
        None => Cow::Borrowed(""),
    }
}

/// The value of the header `grpc-status` for a code.
pub(crate) fn code_value(code: u32) -> HeaderValue {
    match code {
        0 => HeaderValue::from_static("0"),
        1 => HeaderValue::from_static("1"),
        2 => HeaderValue::from_static("2"),
        3 => HeaderValue::from_static("3"),
        4 => HeaderValue::from_static("4"),
        5 => HeaderValue::from_static("5"),
        6 => HeaderValue::from_static("6"),
        7 => HeaderValue::from_static("7"),
        8 => HeaderValue::from_static("8"),
        9 => HeaderValue::from_static("9"),
        10 => HeaderValue::from_static("10"),
        11 => HeaderValue::from_static("11"),
        12 => HeaderValue::from_static("12"),
        13 => HeaderValue::from_static("13"),
        14 => HeaderValue::from_static("14"),
        15 => HeaderValue::from_static("15"),
        16 => HeaderValue::from_static("16"),
        _ => HeaderValue::from(code),
    }
}

/// A message as a header can have it: bytes that are not plain characters as `%` and two digits.
pub(crate) fn escaped(message: &str) -> Cow<'_, str> {
    let needs_escape = message
        .bytes()
        .any(|byte| !(b' '..=b'~').contains(&byte) || byte == b'%');
    if !needs_escape {
        return Cow::Borrowed(message);
    }
    let mut out = String::with_capacity(message.len());
    for byte in message.bytes() {
        if (b' '..=b'~').contains(&byte) && byte != b'%' {
            out.push(char::from(byte));
        } else {
            out.push('%');
            for digit in [byte / 16, byte % 16] {
                let digit = char::from_digit(u32::from(digit), 16).unwrap_or('0');
                out.push(digit.to_ascii_uppercase());
            }
        }
    }
    Cow::Owned(out)
}

/// The message in a header. What is not written as it should be stays as it is.
fn unescaped(message: &[u8]) -> String {
    if !message.contains(&b'%') {
        return String::from_utf8_lossy(message).into_owned();
    }
    let mut out = Vec::with_capacity(message.len());
    let mut rest = message;
    while let Some((&first, after)) = rest.split_first() {
        let digits = after.split_at_checked(2).and_then(|(digits, after)| {
            let digits = str::from_utf8(digits).ok()?;
            let value = u8::from_str_radix(digits, 16).ok()?;
            (first == b'%').then_some((value, after))
        });
        let (byte, after) = digits.unwrap_or((first, after));
        out.push(byte);
        rest = after;
    }
    match String::from_utf8(out) {
        Ok(text) => text,
        Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use http::{HeaderMap, HeaderValue, StatusCode};

    use super::{Status, escaped, unescaped};

    // [PRG-75]
    #[test]
    fn messages_go_through_a_header() {
        let message = "50% för\nAda \t☺";
        assert_eq!(escaped("50% ö"), "50%25 %C3%B6");
        assert_eq!(unescaped(escaped(message).as_bytes()), message);
        assert_eq!(unescaped(b"5% %zz %4"), "5% %zz %4");
    }

    // [PRG-75]
    #[test]
    fn an_answer_without_a_status_has_the_one_that_http_stands_for() {
        let code = |http| Status::of_trailers(HeaderMap::new(), http).code;
        assert_eq!(code(StatusCode::OK), 2);
        assert_eq!(code(StatusCode::NOT_FOUND), 12);
        assert_eq!(code(StatusCode::BAD_GATEWAY), 14);
        let repeatable = |http| Status::of_trailers(HeaderMap::new(), http).repeatable;
        assert!(repeatable(StatusCode::TOO_MANY_REQUESTS));
        assert!(!repeatable(StatusCode::BAD_GATEWAY));
        let mut said = HeaderMap::new();
        said.insert("grpc-status", HeaderValue::from_static("5"));
        said.insert("grpc-message", HeaderValue::from_static("no%20order"));
        said.insert("content-type", HeaderValue::from_static("application/grpc"));
        said.insert("x-more", HeaderValue::from_static("1"));
        let status = Status::of_trailers(said, StatusCode::OK);
        assert_eq!((status.code, status.message.as_ref()), (5, "no order"));
        assert_eq!(status.trailers.len(), 1);
    }

    // [PRG-75]
    #[test]
    fn filtering_trailers_keeps_the_rest_in_their_order() {
        let mut said = HeaderMap::new();
        said.insert("grpc-status", HeaderValue::from_static("5"));
        said.insert("grpc-message", HeaderValue::from_static("no%20order"));
        said.insert("content-type", HeaderValue::from_static("application/grpc"));
        said.append("x-more", HeaderValue::from_static("1"));
        said.append("x-more", HeaderValue::from_static("2"));
        let expected = Status::of_trailers(said.clone(), StatusCode::OK);
        let status = Status::of_trailers_filtered(&said, StatusCode::OK);
        assert_eq!((status.code, status.message.as_ref()), (5, "no order"));
        let kept: Vec<_> = status
            .trailers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_bytes()))
            .collect();
        let wanted: Vec<_> = expected
            .trailers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_bytes()))
            .collect();
        assert_eq!(kept, wanted);
    }

    // [PRG-75]
    #[test]
    fn status_codes_are_written_as_the_same_header_values() {
        for code in 0..=20 {
            let value = super::code_value(code);
            assert_eq!(value.as_bytes(), code.to_string().as_bytes());
        }
    }

    // [PRG-75]
    #[test]
    fn a_whole_answer_keeps_only_its_own_headers_and_plain_messages_borrow() {
        let mut said = HeaderMap::new();
        said.insert("grpc-status", HeaderValue::from_static("5"));
        said.insert("grpc-message", HeaderValue::from_static("no order"));
        said.insert("content-type", HeaderValue::from_static("application/grpc"));
        assert!(Status::only_headers(&said));
        let status = Status::of_answer(&said, StatusCode::OK);
        assert_eq!((status.code, status.message.as_ref()), (5, "no order"));
        assert!(status.trailers.is_empty());
        said.insert("x-more", HeaderValue::from_static("1"));
        assert!(!Status::only_headers(&said));
        assert!(matches!(
            escaped("no order"),
            std::borrow::Cow::Borrowed("no order")
        ));
        assert!(matches!(
            escaped("odd %"),
            std::borrow::Cow::Owned(text) if text == "odd %25"
        ));
    }
}
