//! Answers that point to another address, which the client follows as `fetch` does (PRG-16): the
//! statuses 301, 302, 303, 307, and 308 with a header `location`, at most 20 times. 303, and 301
//! or 302 after a `POST`, go on as a `GET` without a body; the others keep the method and the
//! body. To another origin, only the headers go on that say what the program wants and what the body
//! is, and no certificate of the client is presented: any other header can be a key. A request can
//! say that it is only for its address; then the answer that points elsewhere is the answer.

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use hyper::body::{Bytes, Incoming};
use hyper::header::{
    ACCEPT_ENCODING, HOST, HeaderMap, HeaderName, HeaderValue, LOCATION, PROXY_AUTHORIZATION,
    USER_AGENT,
};
use hyper::{Method, Request, Response, Uri};

use super::pool::Origin;
use super::proxies;
use super::target::{Scheme, Target, target, without_dots};
use super::tls::Identity;
use crate::outgoing::Outgoing;
use crate::problems::HttpProblem;
use crate::shapes::{self, Header};

/// How many answers that point elsewhere are followed for one request.
pub(super) const MOST: usize = 20;

/// The headers of a body, which go when a request goes on without one.
const OF_BODIES: [&str; 4] = [
    "content-encoding",
    "content-language",
    "content-location",
    "content-type",
];

/// The headers that go on to another origin. `fetch`, curl, and the clients of Rust and Go leave out
/// `authorization` and `cookie` there, but not a key in a header of another name, such as
/// `x-api-key`. `runtime.js` has the same list.
const FOR_EVERYBODY: [&str; 16] = [
    "accept",
    "accept-charset",
    "accept-encoding",
    "accept-language",
    "cache-control",
    "content-encoding",
    "content-language",
    "content-location",
    "content-type",
    "if-match",
    "if-modified-since",
    "if-none-match",
    "if-range",
    "if-unmodified-since",
    "range",
    "user-agent",
];

/// The default headers that `fetch` of Node adds when the request has none of them, without
/// `sec-fetch-mode`, which only means something from a page in a browser.
const DEFAULTS: [(&str, &str); 3] = [
    ("accept", "*/*"),
    ("accept-language", "*"),
    ("connection", "keep-alive"),
];

/// Adds the default headers that `headers` does not have.
fn defaults(headers: &mut HeaderMap) {
    for (name, value) in DEFAULTS {
        let name = HeaderName::from_static(name);
        if !headers.contains_key(&name) {
            headers.insert(name, HeaderValue::from_static(value));
        }
    }
}

/// A request, which can be sent again elsewhere.
pub(super) struct Asked {
    pub(super) url: String,
    pub(super) target: Target,
    pub(super) method: Method,
    pub(super) headers: Vec<Header>,
    pub(super) body: Sent,
    /// Whether an answer that points elsewhere is followed.
    pub(super) follows: bool,
    /// The roots that the program trusts, without its certificate, for another server than the first one.
    pub(super) elsewhere: Option<Identity>,
    /// The proxy that the program names, for the addresses after the first one.
    pub(super) proxy: Option<String>,
    /// Whether something was sent, so that the server may have done what was asked.
    pub(super) is_sent: Arc<AtomicBool>,
}

/// The body of a request.
pub(super) enum Sent {
    /// A whole body, which can be sent again.
    Whole(Option<Bytes>),
    /// A body in parts, until it is sent. It cannot be sent twice.
    Parts(Option<Outgoing>),
}

impl Asked {
    /// The request to send, with the header `Host` unless the program gave one.
    pub(super) fn request(&mut self) -> Result<Request<Outgoing>, HttpProblem> {
        let body = match &mut self.body {
            Sent::Whole(bytes) => Outgoing::Whole(bytes.clone()),
            Sent::Parts(parts) => parts
                .take()
                .ok_or_else(|| HttpProblem::Other("a body in parts cannot be sent twice".into()))?,
        };
        let mut request = Request::new(body);
        *request.method_mut() = self.method.clone();
        // A proxy gets the whole URL, unless it only passes on the bytes of a connection.
        let proxy = self.target.proxy.as_ref();
        let proxy = proxy.filter(|_| self.target.scheme == Scheme::Plain && !self.target.goes_on);
        let uri = match proxy {
            Some(_) => format!("http://{}{}", self.target.authority, self.target.path),
            None => self.target.path.clone(),
        };
        *request.uri_mut() = Uri::try_from(uri).map_err(|_| HttpProblem::BadUrl)?;
        let unsendable =
            || HttpProblem::Other("the request has a header that cannot be sent".into());
        shapes::into_map(&self.headers, request.headers_mut()).ok_or_else(unsendable)?;
        if !request.headers().contains_key(ACCEPT_ENCODING) {
            request.headers_mut().insert(
                ACCEPT_ENCODING,
                HeaderValue::from_static("gzip, deflate, br, zstd"),
            );
        }
        if !request.headers().contains_key(USER_AGENT) {
            request
                .headers_mut()
                .insert(USER_AGENT, HeaderValue::from_static("asterion"));
        }
        defaults(request.headers_mut());
        if let Some(login) = proxy.and_then(|proxy| proxy.authorization()) {
            request.headers_mut().insert(PROXY_AUTHORIZATION, login);
        }
        if !request.headers().contains_key(HOST) {
            let authority = HeaderValue::from_str(&self.target.authority);
            let host = authority.map_err(|_| HttpProblem::BadUrl)?;
            request.headers_mut().insert(HOST, host);
        }
        Ok(request)
    }

    /// Whether the program asks for a body without an encoding, with `accept-encoding: identity`.
    pub(super) fn wants_no_encoding(&self) -> bool {
        self.headers.iter().any(|header| {
            is_one_of(header, &[ACCEPT_ENCODING.as_str()])
                && header.value.trim().eq_ignore_ascii_case("identity")
        })
    }

    /// Whether the request may be sent again after a kept connection broke: its method does the
    /// same however often it is sent, and its body can be sent again.
    pub(super) fn can_repeat(&self) -> bool {
        let same = matches!(
            self.method,
            Method::GET | Method::HEAD | Method::OPTIONS | Method::PUT | Method::DELETE
        );
        same && self.is_whole()
    }

    /// Whether its body can be sent again.
    pub(super) fn is_whole(&self) -> bool {
        matches!(self.body, Sent::Whole(_))
    }
}

/// What came from the address that an answer pointed to, for a request that must not be sent twice. The
/// first server may have done what was asked, as one that answers a `POST` with 303 does. So this never
/// says that nothing was done, which a refused connection or the status 429 of the second one would
/// (PRG-152).
pub(super) fn after_answer(
    answered: Result<Response<Incoming>, HttpProblem>,
) -> Result<Response<Incoming>, HttpProblem> {
    let elsewhere = |what: String| {
        HttpProblem::Other(format!(
            "the server redirected to another address, and that did not answer ({what})"
        ))
    };
    match answered {
        Err(HttpProblem::NotConnected(message)) => Err(elsewhere(message)),
        Ok(response) if matches!(response.status().as_u16(), 408 | 425 | 429) => {
            Err(elsewhere(format!("status {}", response.status().as_u16())))
        }
        answered => answered,
    }
}

/// The request that the answer points to, or nothing if it does not point elsewhere.
pub(super) fn next(
    mut asked: Asked,
    response: &Response<Incoming>,
) -> Result<Option<Asked>, HttpProblem> {
    let status = response.status().as_u16();
    if !asked.follows || !matches!(status, 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let Some(location) = response.headers().get(LOCATION) else {
        return Ok(None);
    };
    let invalid =
        || HttpProblem::Other("it redirects to an address that is not a valid URL".into());
    let location = readable(location.as_bytes());
    let url = resolve(&asked.url, &location).ok_or_else(invalid)?;
    let mut next = match target(&url) {
        Ok(next) => next,
        Err(HttpProblem::BadUrl) if has_scheme(&url) && !is_http(&url) => {
            let message = "it redirects to an address that does not start with `https://` or \
                           `http://`";
            return Err(HttpProblem::Other(message.into()));
        }
        Err(HttpProblem::BadUrl) => return Err(invalid()),
        Err(problem) => return Err(problem),
    };
    let to_get = status == 303 && !matches!(asked.method, Method::GET | Method::HEAD)
        || matches!(status, 301 | 302) && asked.method == Method::POST;
    if to_get {
        asked.method = Method::GET;
        asked.body = Sent::Whole(None);
        asked
            .headers
            .retain(|header| !is_one_of(header, &OF_BODIES));
    } else if matches!(asked.body, Sent::Parts(_)) {
        let message = "it redirects to another address, and a body in parts cannot be sent twice";
        return Err(HttpProblem::Other(message.into()));
    }
    next.proxy = proxies::of(&next, asked.proxy.as_deref())?;
    next.identity.clone_from(&asked.target.identity);
    if Origin::of(&next) != Origin::of(&asked.target) {
        next.identity.clone_from(&asked.elsewhere);
        asked
            .headers
            .retain(|header| is_one_of(header, &FOR_EVERYBODY));
    }
    asked.url = url;
    asked.target = next;
    Ok(Some(asked))
}

/// Whether the name of `header` is one of `names`, without regard to upper and lower case.
fn is_one_of(header: &Header, names: &[&str]) -> bool {
    names
        .iter()
        .any(|name| header.name.eq_ignore_ascii_case(name))
}

/// The scheme of a URL, if it starts with one.
fn scheme_of(url: &str) -> Option<&str> {
    let (scheme, _) = url.split_once(':')?;
    let mut characters = scheme.chars();
    let first = characters.next()?;
    let rest = |character: char| character.is_ascii_alphanumeric() || "+-.".contains(character);
    (first.is_ascii_alphabetic() && characters.all(rest)).then_some(scheme)
}

fn has_scheme(url: &str) -> bool {
    scheme_of(url).is_some()
}

fn is_http(url: &str) -> bool {
    scheme_of(url).is_some_and(|scheme| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    })
}

/// The value of a header `location` with each byte that is not ASCII as a `%` code, as in browsers: many
/// servers write letters there as they are.
fn readable(location: &[u8]) -> String {
    let mut text = String::with_capacity(location.len());
    for byte in location {
        if byte.is_ascii() {
            text.push(char::from(*byte));
        } else {
            write!(text, "%{byte:02X}").ok();
        }
    }
    text
}

/// `location` read relative to `base`, as a URL is read on the web, without its fragment.
fn resolve(base: &str, location: &str) -> Option<String> {
    let location = location.trim();
    let location = location
        .split_once('#')
        .map_or(location, |(before, _)| before);
    if let Some(scheme) = scheme_of(location) {
        let rest = location.get(scheme.len()..)?;
        return Some(format!("{}{rest}", scheme.to_ascii_lowercase()));
    }
    let parsed = Uri::try_from(base).ok()?;
    let scheme = parsed.scheme_str()?;
    let authority = parsed.authority()?.as_str();
    // A browser reads a `\` as a `/`, so this can be the address of another server. In a query it stays.
    let (place, query) = location.split_at(location.find('?').unwrap_or(location.len()));
    let location = format!("{}{query}", place.replace('\\', "/"));
    let location = location.as_str();
    if location.starts_with("//") {
        return Some(format!("{scheme}:{location}"));
    }
    let path = parsed.path();
    let joined = if location.starts_with('/') {
        location.to_owned()
    } else if location.is_empty() {
        parsed
            .path_and_query()
            .map_or("/", |path| path.as_str())
            .to_owned()
    } else if location.starts_with('?') {
        format!("{path}{location}")
    } else {
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        format!("{folder}/{location}")
    };
    let (path, query) = joined
        .split_once('?')
        .map_or((joined.as_str(), None), |(path, query)| (path, Some(query)));
    let path = without_dots(path);
    let query = query.map(|query| format!("?{query}")).unwrap_or_default();
    Some(format!("{scheme}://{authority}{path}{query}"))
}

#[cfg(test)]
mod tests {
    use super::{readable, resolve};

    // [PRG-16]
    #[test]
    fn a_backslash_is_a_slash_in_a_path_and_stays_in_a_query() {
        let from = "http://a.test/x/y";
        let found = |location| resolve(from, location).unwrap_or_default();
        assert_eq!(found("z\\..\\w?file=C:\\x"), "http://a.test/x/w?file=C:\\x");
        assert_eq!(found("?file=C:\\x"), "http://a.test/x/y?file=C:\\x");
        assert_eq!(found("\\\\b.test\\x"), "http://b.test/x");
    }

    // [PRG-16]
    #[test]
    fn letters_in_a_location_become_codes_of_their_bytes() {
        assert_eq!(readable("/ä?q=ö#x".as_bytes()), "/%C3%A4?q=%C3%B6#x");
        // Not UTF-8, and what is a code already.
        assert_eq!(readable(b"/\xe4/%C3%A4"), "/%E4/%C3%A4");
    }

    // [PRG-16]
    #[test]
    fn locations_are_read_relative_to_the_url_of_the_request() {
        let base = "http://a.test:8080/a/b/c?x=1";
        let cases = [
            ("../d?q=1", "http://a.test:8080/a/d?q=1"),
            ("d", "http://a.test:8080/a/b/d"),
            ("/e#top", "http://a.test:8080/e"),
            ("?y=2", "http://a.test:8080/a/b/c?y=2"),
            ("//b.test/f", "http://b.test/f"),
            ("HTTPS://c.test/", "https://c.test/"),
            ("./", "http://a.test:8080/a/b/"),
            ("../../../..", "http://a.test:8080/"),
        ];
        for (location, expected) in cases {
            assert_eq!(
                resolve(base, location).as_deref(),
                Some(expected),
                "{location}"
            );
        }
    }
}
