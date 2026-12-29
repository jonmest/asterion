//! How long the body of an answer is, which the server says and not the program. A client that is told another length
//! takes a part of the next answer on the connection for this one, or the rest of this one for the next. Behind a
//! proxy, whose connections many people share, the next answer is that of somebody else.

use hyper::header::{CONTENT_LENGTH, HeaderValue, TRANSFER_ENCODING};
use hyper::{Method, Response, StatusCode};

use crate::outgoing::Outgoing;

/// Takes away what the headers of an answer to a request with the method `asked` say about its length, unless it
/// belongs there: hyper adds what is right.
pub(super) fn keep_right(response: &mut Response<Outgoing>, asked: &Method) {
    // Not even for `Head`: the client of Java fails for it (RFC 9110, 8.6).
    let has_none = matches!(
        response.status(),
        StatusCode::NO_CONTENT | StatusCode::RESET_CONTENT
    );
    let is_right = match response.body() {
        _ if has_none => false,
        // hyper keeps to this length, and ends the connection if less comes.
        Outgoing::Parts { .. } => true,
        // The length that the body would have.
        Outgoing::Whole(None) => *asked == Method::HEAD,
        Outgoing::Whole(Some(_)) => false,
    };
    let headers = response.headers_mut();
    headers.remove(TRANSFER_ENCODING);
    let mut lengths = headers.get_all(CONTENT_LENGTH).iter();
    let one = lengths.next().filter(|_| lengths.next().is_none());
    let length = one
        .filter(|one| is_right && is_number(one))
        .and_then(|one| one.to_str().ok()?.parse().ok());
    let Some(length) = length else {
        headers.remove(CONTENT_LENGTH);
        return;
    };
    // The answers to `Head`, and those with this status, say how long another answer would be.
    if *asked != Method::HEAD && response.status() != StatusCode::NOT_MODIFIED {
        response.body_mut().has_length(length);
    }
}

fn is_number(value: &HeaderValue) -> bool {
    let digits = value.as_bytes();
    !digits.is_empty() && digits.len() < 19 && digits.iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use hyper::header::{CONTENT_LENGTH, TRANSFER_ENCODING};
    use hyper::{Method, Response};

    use super::keep_right;
    use crate::outgoing::Outgoing;

    /// The length that is left of the ones that the program gave.
    fn left(asked: &Method, status: u16, body: &str, lengths: &[&str]) -> Option<String> {
        let mut response = Response::builder().status(status);
        for length in lengths {
            response = response.header(CONTENT_LENGTH, *length);
        }
        let response = response.header(TRANSFER_ENCODING, "chunked");
        let mut response = response.body(Outgoing::whole(body.into())).ok()?;
        keep_right(&mut response, asked);
        assert!(!response.headers().contains_key(TRANSFER_ENCODING));
        let left = response.headers().get(CONTENT_LENGTH)?;
        left.to_str().ok().map(str::to_owned)
    }

    // [PRG-18]
    #[test]
    fn the_program_says_no_length_of_a_body_that_is_sent() {
        for length in ["99", "2", "4", "x", "-1"] {
            assert_eq!(left(&Method::GET, 200, "body", &[length]), None);
        }
        assert_eq!(left(&Method::GET, 200, "", &["5"]), None);
        assert_eq!(left(&Method::GET, 304, "", &["5"]), None);
        assert_eq!(left(&Method::HEAD, 200, "", &["5"]), Some("5".into()));
        assert_eq!(left(&Method::HEAD, 304, "", &["5"]), Some("5".into()));
        assert_eq!(left(&Method::HEAD, 204, "", &["5"]), None);
        assert_eq!(left(&Method::HEAD, 200, "", &["5", "6"]), None);
        assert_eq!(left(&Method::HEAD, 200, "", &["+5"]), None);
    }
}
