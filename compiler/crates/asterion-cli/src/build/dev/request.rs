//! Reads the requests of HTTP/1.1 that `asterion dev` gets (PKG-22).

/// The most that the head of a request may have, as a browser sends far less.
const MAX_HEAD: usize = 64 * 1024;

/// The most that the body of a request may have, as for `HttpServer` (PRG-18).
const MAX_BODY: usize = 16 * 1024 * 1024;

/// A request that was read whole.
pub(crate) struct Request {
    pub(crate) method: String,
    /// The path and the query, as in `/notes?tag=a`.
    pub(crate) target: String,
    /// The lines of the headers, without the first line and the empty line at the end.
    pub(crate) headers: Vec<String>,
    pub(crate) body: Vec<u8>,
}

/// What the bytes that came so far are.
pub(crate) enum Read {
    /// The start of a request.
    Partial,
    Whole(Request),
    /// Not a request of HTTP/1.1, or one that is too large.
    Bad,
}

/// Reads the request at the start of `bytes`.
pub(crate) fn read(bytes: &[u8]) -> Read {
    let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
        return if bytes.len() > MAX_HEAD {
            Read::Bad
        } else {
            Read::Partial
        };
    };
    let (head, rest) = bytes.split_at(end);
    let body = rest.get(4..).unwrap_or_default();
    let Ok(head) = str::from_utf8(head) else {
        return Read::Bad;
    };
    let mut lines = head.split("\r\n");
    let first: Vec<&str> = lines.next().unwrap_or_default().split(' ').collect();
    let [method, target, version] = first.as_slice() else {
        return Read::Bad;
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Read::Bad;
    }
    let headers: Vec<String> = lines.map(str::to_owned).collect();
    let length = match header(&headers, "content-length").map(str::parse::<usize>) {
        None => 0,
        Some(Ok(length)) if length <= MAX_BODY => length,
        Some(Ok(_) | Err(_)) => return Read::Bad,
    };
    // A body in parts is not read. Browsers send the length of what they send.
    if header(&headers, "transfer-encoding").is_some() {
        return Read::Bad;
    }
    match body.get(..length) {
        Some(body) => Read::Whole(Request {
            method: (*method).to_owned(),
            target: (*target).to_owned(),
            headers,
            body: body.to_vec(),
        }),
        None => Read::Partial,
    }
}

/// The value of the header `name`, which is in small letters.
pub(crate) fn header<'request>(headers: &'request [String], name: &str) -> Option<&'request str> {
    headers.iter().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then_some(value.trim())
    })
}

#[cfg(test)]
mod tests {
    use super::{Read, read};

    fn whole(bytes: &[u8]) -> (String, String, Vec<u8>) {
        match read(bytes) {
            Read::Whole(request) => (request.method, request.target, request.body),
            Read::Partial | Read::Bad => (String::new(), String::new(), Vec::new()),
        }
    }

    // [PKG-22]
    #[test]
    fn a_request_is_read_when_it_is_whole() {
        assert!(matches!(read(b"GET / HTTP/1.1\r\nhost: a"), Read::Partial));
        let get = whole(b"GET /a?b HTTP/1.1\r\nhost: a\r\n\r\n");
        assert_eq!(get, ("GET".to_owned(), "/a?b".to_owned(), Vec::new()));
        let post = b"POST /n HTTP/1.1\r\nContent-Length: 2\r\n\r\nhi";
        assert_eq!(whole(post).2, b"hi");
        let partial = b"POST /n HTTP/1.1\r\ncontent-length: 3\r\n\r\nhi";
        assert!(matches!(read(partial), Read::Partial));
        assert!(matches!(read(b"GET x HTTP/1.1\r\n\r\n"), Read::Bad));
        assert!(matches!(read(b"hello\r\n\r\n"), Read::Bad));
    }
}
