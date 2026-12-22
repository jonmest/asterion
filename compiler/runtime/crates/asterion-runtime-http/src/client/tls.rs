//! TLS for `https` URLs with rustls (PRG-16). The certificate of the server and its names are
//! always checked, against the root certificates of the system, as `tls` of `asterion-runtime-io`
//! says. The client offers HTTP/2 and
//! HTTP/1.1, and the server chooses.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use asterion_runtime_io::tls;
use rustls::ConfigBuilder;
use rustls::client::{ClientConfig, WantsClientCert};
use rustls::pki_types::ServerName;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::problems::{self, HttpProblem};
use crate::server::keys::{self, KeyFiles};
use crate::shapes::TlsKeys;

/// The settings of every TLS connection of the client, or why there are none.
static CONFIG: OnceLock<Result<Arc<ClientConfig>, HttpProblem>> = OnceLock::new();

/// The settings of TLS: those of the certificate that the client presents, or those that every
/// request without one shares, made the first time they are needed.
pub(super) fn config(identity: Option<&Identity>) -> Result<Arc<ClientConfig>, HttpProblem> {
    if let Some(identity) = identity {
        return Ok(Arc::clone(&identity.config));
    }
    let made = CONFIG.get_or_init(|| Ok(finished(builder()?.with_no_client_auth())));
    made.clone()
}

/// The settings of TLS before they say whether the client presents a certificate.
fn builder() -> Result<ConfigBuilder<ClientConfig, WantsClientCert>, HttpProblem> {
    tls::builder().map_err(|problem| no_answer(&problem.0))
}

/// The same settings with only HTTP/1.1, for a connection that goes on in another protocol.
pub(super) fn only_http1(config: &ClientConfig) -> Arc<ClientConfig> {
    let mut config = config.clone();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(config)
}

/// The settings of TLS, which offer HTTP/2 and HTTP/1.1.
fn finished(mut config: ClientConfig) -> Arc<ClientConfig> {
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Arc::new(config)
}

/// A certificate that the client presents, with a number that no other one has, so that a
/// connection is only kept for requests with the same one.
#[derive(Clone)]
pub(super) struct Identity {
    number: u64,
    config: Arc<ClientConfig>,
}

impl Identity {
    pub(super) fn number(&self) -> u64 {
        self.number
    }
}

/// A certificate that was read, with what was in its files.
struct Read {
    files: KeyFiles,
    identity: Identity,
}

/// The certificates that were read, by their paths.
static READ: Mutex<BTreeMap<TlsKeys, Read>> = Mutex::new(BTreeMap::new());

/// The certificate and the key in two files. The files are read for each request, so that new
/// ones are used at once, but the settings of TLS are only made again when they changed.
pub(super) fn identity(keys: &TlsKeys) -> Result<Identity, HttpProblem> {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let files = KeyFiles::read(keys);
    let kept = || READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(before) = kept().get(keys)
        && before.files == files
    {
        return Ok(before.identity.clone());
    }
    let pair = files.pair(keys)?;
    let config = builder()?.with_client_auth_cert(pair.chain, pair.private);
    let identity = Identity {
        number: LAST.fetch_add(1, Ordering::Relaxed) + 1,
        config: finished(config.map_err(|error| keys::refused(&error, keys))?),
    };
    let read = Read {
        files,
        identity: identity.clone(),
    };
    kept().insert(keys.clone(), read);
    Ok(identity)
}

/// `NoAnswer` with the message of the system.
fn no_answer(message: &str) -> HttpProblem {
    HttpProblem::NoAnswer(format!("no answer came ({message})"))
}

/// Makes `stream` a TLS connection to `host`, whose certificate is checked.
pub(super) async fn connect(
    config: Arc<ClientConfig>,
    host: &str,
    stream: TcpStream,
) -> Result<TlsStream<TcpStream>, HttpProblem> {
    let name = ServerName::try_from(host.to_owned()).map_err(|_| {
        no_answer(&format!(
            "`{host}` is not a name that a certificate can have"
        ))
    })?;
    let connected = TlsConnector::from(config).connect(name, stream).await;
    connected.map_err(|error| of_handshake(&error, host))
}

/// Whether the server chose HTTP/2 during the handshake (ALPN).
pub(super) fn is_http2(stream: &TlsStream<TcpStream>) -> bool {
    stream.get_ref().1.alpn_protocol() == Some(b"h2")
}

/// The problem of a TLS handshake that failed, with the variants that `fetch` of Node gives.
fn of_handshake(error: &io::Error, host: &str) -> HttpProblem {
    let inner = error.get_ref().and_then(|inner| inner.downcast_ref());
    if let Some(rustls::Error::InvalidCertificate(certificate)) = inner {
        return no_answer(&tls::of_certificate(certificate, host));
    }
    if let Some(problem) = problems::of_alert(error) {
        return problem;
    }
    if inner.is_some() {
        return no_answer(&error.to_string());
    }
    if matches!(
        error.kind(),
        io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset | io::ErrorKind::BrokenPipe
    ) {
        let message =
            "Client network socket disconnected before secure TLS connection was established";
        return HttpProblem::Closed(message.to_owned());
    }
    no_answer(&error.to_string())
}

#[cfg(test)]
mod tests {
    use std::io;

    use rustls::CertificateError;

    use super::of_handshake;
    use crate::problems::HttpProblem;

    /// The problem of a handshake that failed because of `error`.
    fn problem(error: CertificateError) -> HttpProblem {
        let error = rustls::Error::InvalidCertificate(error);
        of_handshake(&io::Error::new(io::ErrorKind::InvalidData, error), "a.test")
    }

    // [PRG-16]
    #[test]
    fn certificates_that_are_not_accepted_give_no_answer_as_in_node() {
        let expired = HttpProblem::NoAnswer("no answer came (certificate has expired)".into());
        assert_eq!(problem(CertificateError::Expired), expired);
        let unknown = "no answer came (unable to verify the first certificate)";
        let unknown = HttpProblem::NoAnswer(unknown.into());
        assert_eq!(problem(CertificateError::UnknownIssuer), unknown);
        let named = problem(CertificateError::NotValidForName);
        assert!(matches!(named, HttpProblem::NoAnswer(text) if text.contains("a.test")));
    }

    // [PRG-16]
    #[test]
    fn a_server_that_closes_during_the_handshake_closed_the_connection() {
        let closed = of_handshake(&io::ErrorKind::UnexpectedEof.into(), "a.test");
        assert!(matches!(closed, HttpProblem::Closed(_)));
    }
}
