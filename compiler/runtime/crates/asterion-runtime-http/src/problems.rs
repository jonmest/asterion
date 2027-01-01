//! What went wrong with a request or a server, as `HttpProblem` of `std/net/http` says.

use std::error::Error;
use std::io;
use std::sync::Arc;

use asterion_runtime_io::names::Unknown;
use asterion_runtime_io::results;
use asterion_runtime_values::{text, values};

use crate::shapes::Call;

/// What a request or a server can fail with: the variants of `HttpProblem` that this crate makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum HttpProblem {
    /// There was no connection, so the server got nothing.
    NotConnected(String),
    ConnectionLost(String),
    TimedOut,
    BadUrl,
    NotAllowed,
    InUse,
    Other(String),
}

/// What a problem is about: an address, and whether sending the request again does no more than
/// sending it once.
#[derive(Debug, Clone)]
pub(super) struct About {
    pub(super) url: Arc<str>,
    pub(super) repeatable: bool,
}

impl About {
    /// A request of the client. It can be sent again if its method says so (RFC 9110, 9.2.2), or if it
    /// has a key by which the server knows it again.
    pub(super) fn call(request: &Call) -> About {
        let mut names = request.headers.iter();
        About {
            url: Arc::from(request.url.as_str()),
            repeatable: !matches!(request.method, "POST" | "PATCH")
                || names.any(|header| header.is_named("idempotency-key")),
        }
    }

    /// An address of a server or of its client, which no request goes to.
    pub(super) fn server(address: &str) -> About {
        About {
            url: Arc::from(address),
            repeatable: false,
        }
    }

    /// An address that is already shared, as that of a connection.
    pub(super) fn shared(url: Arc<str>) -> About {
        About {
            url,
            repeatable: false,
        }
    }
}

impl HttpProblem {
    /// The `HttpProblem` value. The numbers are those of the declaration in `std/net/http/response`.
    pub(super) fn object(&self) -> u64 {
        match self {
            HttpProblem::NotConnected(message) => results::problem(0, Some(message)),
            HttpProblem::ConnectionLost(message) => results::problem(1, Some(message)),
            HttpProblem::TimedOut => results::problem(2, None),
            HttpProblem::BadUrl => results::problem(4, None),
            HttpProblem::NotAllowed => results::problem(8, None),
            HttpProblem::InUse => results::problem(9, None),
            HttpProblem::Other(message) => results::problem(10, Some(message)),
        }
    }

    /// Why, in words, for gRPC.
    #[cfg(feature = "tls")]
    pub(super) fn message(&self) -> &str {
        match self {
            HttpProblem::NotConnected(message)
            | HttpProblem::ConnectionLost(message)
            | HttpProblem::Other(message) => message,
            HttpProblem::TimedOut => "it did not answer in time",
            HttpProblem::BadUrl => "this is not an address",
            HttpProblem::NotAllowed => "this address cannot be used here",
            HttpProblem::InUse => "the address is already in use",
        }
    }

    /// `Err(HttpError { url, problem, repeatable })` of a request that the program sent.
    pub(super) fn failure(&self, about: &About) -> u64 {
        let fields = [
            text::new(about.url.as_ref()),
            self.object(),
            u64::from(about.repeatable),
        ];
        results::err(values::fields(0, &fields, 0b11))
    }

    /// The same of a server at `address`, or of a client that asked it from there.
    pub(super) fn failure_at(&self, address: &str) -> u64 {
        self.failure(&About::server(address))
    }

    /// The same of a connection whose address is already shared.
    pub(super) fn failure_shared(&self, address: &Arc<str>) -> u64 {
        self.failure(&About::shared(Arc::clone(address)))
    }

    /// The problem of a client that went away while its request was answered.
    pub(super) fn client_gone() -> HttpProblem {
        HttpProblem::ConnectionLost("the client closed the connection".to_owned())
    }
}

/// The problem of a server that could not listen.
pub(super) fn of_listening(error: &io::Error) -> HttpProblem {
    match error.raw_os_error() {
        Some(libc::EADDRINUSE) => HttpProblem::InUse,
        Some(libc::EACCES | libc::EPERM) => HttpProblem::NotAllowed,
        Some(libc::EINVAL | libc::EADDRNOTAVAIL) | None => HttpProblem::BadUrl,
        Some(_) => HttpProblem::Other(error.to_string()),
    }
}

/// The problem of a connection that could not be made.
pub(super) fn of_connecting(error: &io::Error) -> HttpProblem {
    let reason = match error.raw_os_error() {
        Some(libc::ECONNREFUSED) => {
            "nothing is listening there, so the connection was refused".to_owned()
        }
        Some(libc::ETIMEDOUT) => "it does not answer".to_owned(),
        _ => error.to_string(),
    };
    HttpProblem::NotConnected(reason)
}

/// The problem of a server whose name has no address.
pub(super) fn of_name(unknown: Unknown) -> HttpProblem {
    HttpProblem::NotConnected(unknown.to_string())
}

/// The problem of a connection that the other side ended too early.
pub(super) fn other_side_closed() -> HttpProblem {
    HttpProblem::ConnectionLost("the other side closed it".to_owned())
}

/// The words before the name of an alert of TLS in a message of rustls.
const ALERT: &str = "received fatal alert: ";

/// The alerts with which a server refuses the certificate of its client.
const REFUSALS: [&str; 8] = [
    "AccessDenied",
    "BadCertificate",
    "CertificateExpired",
    "CertificateRevoked",
    "CertificateUnknown",
    // The signature is not that of the authority, as after an authority with the same name got a new key.
    "DecryptError",
    "UnknownCA",
    "UnsupportedCertificate",
];

/// The problem of a server that wants another certificate of the client, if an alert of TLS that
/// led to `error` says so. A server says it after the handshake with TLS 1.3, so the alert is the
/// cause of an error of hyper, and hyper only keeps its text for HTTP/2.
pub(super) fn of_alert(error: &(dyn Error + 'static)) -> Option<HttpProblem> {
    let mut cause = Some(error);
    while let Some(error) = cause {
        let text = error.to_string();
        if let Some((_, alert)) = text.split_once(ALERT) {
            if alert == "CertificateRequired" {
                let message = "no answer came (the server asks for a certificate of the client)";
                return Some(HttpProblem::Other(message.to_owned()));
            }
            let message =
                "no answer came (the server did not accept the certificate of the client)";
            let refused = REFUSALS.contains(&alert);
            return refused.then(|| HttpProblem::Other(message.to_owned()));
        }
        cause = error.source();
    }
    None
}

/// Whether the other side closed the connection without ending it, as Node does when it does not
/// accept the certificate of a client.
fn is_reset(error: &hyper::Error) -> bool {
    let cause = error
        .source()
        .and_then(|cause| cause.downcast_ref::<io::Error>());
    cause.is_some_and(|cause| {
        matches!(
            cause.kind(),
            io::ErrorKind::ConnectionReset
                | io::ErrorKind::BrokenPipe
                | io::ErrorKind::UnexpectedEof
        )
    })
}

/// The problem of a request or an answer that broke off.
pub(super) fn of_hyper(error: &hyper::Error) -> HttpProblem {
    if let Some(problem) = of_alert(error) {
        return problem;
    }
    if let Some(problem) = of_http2(error) {
        return problem;
    }
    if error.is_incomplete_message() || error.is_closed() || error.is_canceled() || is_reset(error)
    {
        return other_side_closed();
    }
    if error.is_timeout() {
        return HttpProblem::TimedOut;
    }
    HttpProblem::Other(format!("no answer came ({error})"))
}

/// The problem of an answer over HTTP/2 with too large a head, in the words that hyper has for one over HTTP/1.1.
#[cfg(feature = "tls")]
pub(super) fn head_too_large() -> HttpProblem {
    HttpProblem::Other("no answer came (message head is too large)".to_owned())
}

/// Whether the server says that it did not begin the request, as when it takes no more of them on this connection
/// (RFC 9113, 8.7). Servers do so in ordinary work: nginx after a thousand requests, and everyone who is replaced.
#[cfg(feature = "tls")]
pub(super) fn is_untouched(error: &hyper::Error) -> bool {
    let cause = error.source();
    let cause = cause.and_then(|cause| cause.downcast_ref::<h2::Error>());
    cause.is_some_and(|cause| {
        cause.is_remote()
            && (cause.is_go_away()
                || cause.is_reset() && cause.reason() == Some(h2::Reason::REFUSED_STREAM))
    })
}

/// Only HTTP/2 can say it.
#[cfg(not(feature = "tls"))]
pub(super) fn is_untouched(_error: &hyper::Error) -> bool {
    false
}

/// The problem of a request over HTTP/2 that the server ended, or whose connection broke.
#[cfg(feature = "tls")]
fn of_http2(error: &hyper::Error) -> Option<HttpProblem> {
    let cause = error.source()?.downcast_ref::<h2::Error>()?;
    if cause.is_io() {
        return Some(other_side_closed());
    }
    let reason = cause.reason().filter(|_| cause.is_remote())?;
    Some(HttpProblem::ConnectionLost(format!(
        "the other side ended the request: {}",
        reason.description()
    )))
}

#[cfg(not(feature = "tls"))]
fn of_http2(_error: &hyper::Error) -> Option<HttpProblem> {
    None
}

/// The problem of a body that broke off before it ended.
pub(super) fn of_body(error: &hyper::Error) -> HttpProblem {
    let cause = error.source();
    if let Some(cause) = cause.and_then(|cause| cause.downcast_ref::<io::Error>())
        && matches!(
            cause.kind(),
            io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData
        )
    {
        // The server is still there, and what it sends is no HTTP.
        return HttpProblem::Other(format!("the answer breaks the rules of HTTP ({cause})"));
    }
    if error.to_string() == "error reading a body from connection" {
        return other_side_closed();
    }
    of_hyper(error)
}

#[cfg(test)]
mod tests {
    use std::io;

    use asterion_abi::is_variant;
    use asterion_runtime_values::values;

    use super::{HttpProblem, of_alert, of_listening};

    // [PRG-16]
    #[test]
    fn a_problem_has_the_number_of_its_variant_in_the_library() {
        for problem in [
            HttpProblem::NotConnected(String::new()),
            HttpProblem::ConnectionLost(String::new()),
            HttpProblem::TimedOut,
            HttpProblem::BadUrl,
            HttpProblem::NotAllowed,
            HttpProblem::InUse,
            HttpProblem::Other(String::new()),
        ] {
            let number = values::tag(problem.object());
            let name = format!("{problem:?}");
            assert!(
                is_variant("net/http/response HttpProblem", number, &name),
                "{name}"
            );
        }
    }

    // [PRG-16]
    #[test]
    fn an_alert_about_the_certificate_of_the_client_is_said_in_words() {
        for alert in ["CertificateExpired", "UnknownCA", "DecryptError"] {
            let error = io::Error::other(format!("received fatal alert: {alert}"));
            let refused =
                "no answer came (the server did not accept the certificate of the client)";
            assert_eq!(
                of_alert(&error),
                Some(HttpProblem::Other(refused.to_owned()))
            );
        }
        let other = io::Error::other("received fatal alert: InternalError");
        assert_eq!(of_alert(&other), None);
    }

    #[test]
    fn errors_of_listening_are_problems() {
        let used = io::Error::from_raw_os_error(libc::EADDRINUSE);
        assert_eq!(of_listening(&used), HttpProblem::InUse);
        let refused = io::Error::from_raw_os_error(libc::EACCES);
        assert_eq!(of_listening(&refused), HttpProblem::NotAllowed);
    }
}
