//! What went wrong with a request or a server, as `HttpProblem` says, with the messages of Node.

use std::error::Error;
use std::io;
use std::net::SocketAddr;

use asterion_runtime_io::{addresses, results};
use asterion_runtime_values::{text, values};

use crate::shapes::Request;

/// A variant of `HttpProblem`, in the order of its declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum HttpProblem {
    BadUrl,
    Refused(String),
    NameNotFound(String),
    TimedOut(String),
    Closed(String),
    NoAnswer(String),
    InUse,
    NotAllowed,
}

/// What a problem is about: an address, and whether sending the request again does no more than
/// sending it once.
#[derive(Debug, Clone)]
pub(super) struct About {
    pub(super) url: String,
    pub(super) repeatable: bool,
}

impl About {
    /// A request of the client. It can be sent again if its method says so (RFC 9110, 9.2.2), or if it
    /// has a key by which the server knows it again.
    pub(super) fn request(request: &Request) -> About {
        let mut names = request.headers.iter().map(|header| header.name.as_str());
        About {
            url: request.url.clone(),
            repeatable: !matches!(request.method, "POST" | "PATCH")
                || names.any(|name| name.eq_ignore_ascii_case("idempotency-key")),
        }
    }

    /// An address of a server or of its client, which no request goes to.
    pub(super) fn server(address: &str) -> About {
        About {
            url: address.to_owned(),
            repeatable: false,
        }
    }
}

impl HttpProblem {
    /// The `HttpProblem` value.
    pub(super) fn object(&self) -> u64 {
        match self {
            HttpProblem::BadUrl => results::problem(0, None),
            HttpProblem::Refused(message) => results::problem(1, Some(message)),
            HttpProblem::NameNotFound(message) => results::problem(2, Some(message)),
            HttpProblem::TimedOut(message) => results::problem(3, Some(message)),
            HttpProblem::Closed(message) => results::problem(4, Some(message)),
            HttpProblem::NoAnswer(message) => results::problem(5, Some(message)),
            HttpProblem::InUse => results::problem(7, None),
            HttpProblem::NotAllowed => results::problem(8, None),
        }
    }

    /// The message of the system in the problem, if it has one.
    #[cfg(feature = "tls")]
    pub(super) fn message(&self) -> &str {
        match self {
            HttpProblem::Refused(message)
            | HttpProblem::NameNotFound(message)
            | HttpProblem::TimedOut(message)
            | HttpProblem::Closed(message)
            | HttpProblem::NoAnswer(message) => message,
            HttpProblem::BadUrl | HttpProblem::InUse | HttpProblem::NotAllowed => "",
        }
    }

    /// `Err(HttpError { url, problem, repeatable })` of a request that the program sent.
    pub(super) fn failure(&self, about: &About) -> u64 {
        let fields = [
            text::new(&about.url),
            self.object(),
            u64::from(about.repeatable),
        ];
        results::err(values::fields(0, &fields, 0b11))
    }

    /// The same of a server at `address`, or of a client that asked it from there.
    pub(super) fn failure_at(&self, address: &str) -> u64 {
        self.failure(&About::server(address))
    }

    /// The problem of a client that went away while its request was answered.
    pub(super) fn client_gone() -> HttpProblem {
        HttpProblem::Closed("the client went away".to_owned())
    }
}

/// The problem of a server that could not listen.
pub(super) fn of_listening(error: &io::Error, address: &str) -> HttpProblem {
    match error.raw_os_error() {
        Some(libc::EADDRINUSE) => HttpProblem::InUse,
        Some(libc::EACCES | libc::EPERM) => HttpProblem::NotAllowed,
        Some(libc::EINVAL | libc::EADDRNOTAVAIL) | None => HttpProblem::BadUrl,
        Some(_) => HttpProblem::NoAnswer(format!("listen {error} {address}")),
    }
}

/// The problem of a connection to `address` that could not be made, as `fetch` of Node says it.
pub(super) fn of_connecting(error: &io::Error, address: SocketAddr) -> HttpProblem {
    let address = addresses::text(address);
    match error.raw_os_error() {
        Some(libc::ECONNREFUSED) => HttpProblem::Refused(format!("connect ECONNREFUSED {address}")),
        Some(libc::ETIMEDOUT) => HttpProblem::TimedOut(format!("connect ETIMEDOUT {address}")),
        Some(libc::ECONNRESET) => HttpProblem::Closed(format!("read ECONNRESET {address}")),
        _ => HttpProblem::NoAnswer(format!("no answer came ({error})")),
    }
}

/// The problem of a name of a server that was not found.
pub(super) fn name_not_found(host: &str) -> HttpProblem {
    HttpProblem::NameNotFound(format!("getaddrinfo ENOTFOUND {host}"))
}

/// The words before the name of an alert of TLS in a message of rustls.
const ALERT: &str = "received fatal alert: ";

/// The alerts with which a server refuses the certificate of its client.
const REFUSALS: [&str; 7] = [
    "AccessDenied",
    "BadCertificate",
    "CertificateExpired",
    "CertificateRevoked",
    "CertificateUnknown",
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
                return Some(HttpProblem::NoAnswer(message.to_owned()));
            }
            let message =
                "no answer came (the server did not accept the certificate of the client)";
            let refused = REFUSALS.contains(&alert);
            return refused.then(|| HttpProblem::NoAnswer(message.to_owned()));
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
    if error.is_incomplete_message() || error.is_closed() || error.is_canceled() || is_reset(error)
    {
        return HttpProblem::Closed("other side closed".to_owned());
    }
    if error.is_timeout() {
        return HttpProblem::TimedOut(error.to_string());
    }
    HttpProblem::NoAnswer(format!("no answer came ({error})"))
}

/// The problem of a body that broke off before it ended.
pub(super) fn of_body(error: &hyper::Error) -> HttpProblem {
    if error.to_string() == "error reading a body from connection" {
        return HttpProblem::Closed("other side closed".to_owned());
    }
    of_hyper(error)
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{HttpProblem, of_listening};

    #[test]
    fn errors_of_listening_are_the_problems_of_javascript() {
        let used = io::Error::from_raw_os_error(libc::EADDRINUSE);
        assert_eq!(of_listening(&used, "a:1"), HttpProblem::InUse);
        let refused = io::Error::from_raw_os_error(libc::EACCES);
        assert_eq!(of_listening(&refused, "a:1"), HttpProblem::NotAllowed);
    }
}
