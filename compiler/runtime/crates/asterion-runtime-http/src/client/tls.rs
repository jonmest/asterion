//! TLS for `https` URLs with rustls (PRG-16). The certificate of the server and its names are
//! always checked, against the root certificates of the system, as `tls` of `asterion-runtime-io`
//! says. The client offers HTTP/2 and
//! HTTP/1.1, and the server chooses.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::{fs, io};

use asterion_runtime_io::tls;
use rustls::ConfigBuilder;
use rustls::client::{ClientConfig, WantsClientCert};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::problems::{self, HttpProblem};
use crate::server::certificates::keys::{self, KeyFiles};
use crate::shapes::Trust;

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

/// What a client wants of TLS that is not the usual, with a number that nothing else has, so that a
/// connection is only kept for requests with the same.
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

/// What is in the files of a client.
#[derive(PartialEq, Eq)]
struct Files {
    keys: Option<KeyFiles>,
    roots: Option<Vec<u8>>,
}

/// Files that were read, with what they became.
struct Read {
    files: Files,
    identity: Identity,
}

/// The files that were read, by their paths.
static READ: Mutex<BTreeMap<Trust, Read>> = Mutex::new(BTreeMap::new());

/// The certificate that a client presents and the roots that it trusts, or nothing if both are the usual ones. The
/// files are read for each request, so that new ones are used at once, but the settings of TLS are only made again
/// when they changed.
pub(super) fn identity(trust: &Trust) -> Result<Option<Identity>, HttpProblem> {
    static LAST: AtomicU64 = AtomicU64::new(0);
    if *trust == Trust::default() {
        return Ok(None);
    }
    let files = Files {
        keys: trust.keys.as_ref().map(KeyFiles::read),
        roots: trust.roots.as_ref().and_then(|path| fs::read(path).ok()),
    };
    let kept = || READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(before) = kept().get(trust)
        && before.files == files
    {
        return Ok(Some(before.identity.clone()));
    }
    let builder = match &trust.roots {
        Some(path) => {
            let roots = keys::roots(path, files.roots.as_deref())?;
            tls::builder_with(Arc::new(roots)).map_err(|problem| no_answer(&problem.0))?
        }
        None => builder()?,
    };
    let config = match trust.keys.as_ref().zip(files.keys.as_ref()) {
        Some((keys, files)) => {
            let pair = files.pair(keys)?;
            let config = builder.with_client_auth_cert(pair.chain, pair.private);
            config.map_err(|error| keys::refused(&error, keys))?
        }
        None => builder.with_no_client_auth(),
    };
    let identity = Identity {
        number: LAST.fetch_add(1, Ordering::Relaxed) + 1,
        config: finished(config),
    };
    let read = Read {
        files,
        identity: identity.clone(),
    };
    kept().insert(trust.clone(), read);
    Ok(Some(identity))
}

/// The problem of a connection that could not be encrypted, with the reason.
fn no_answer(message: &str) -> HttpProblem {
    HttpProblem::Other(format!(
        "an encrypted connection to it is not possible: {message}"
    ))
}

/// Makes `stream` a TLS connection to `host`, whose certificate is checked.
pub(super) async fn connect<S>(
    config: Arc<ClientConfig>,
    host: &str,
    stream: S,
) -> Result<TlsStream<S>, HttpProblem>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let name = ServerName::try_from(host.to_owned()).map_err(|_| {
        no_answer(&format!(
            "`{host}` is not a name that a certificate can have"
        ))
    })?;
    let connected = TlsConnector::from(config).connect(name, stream).await;
    connected.map_err(|error| of_handshake(&error, host))
}

/// Whether the server chose HTTP/2 during the handshake (ALPN).
pub(super) fn is_http2<S>(stream: &TlsStream<S>) -> bool {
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
        let message = "it closed the connection before it was encrypted";
        return HttpProblem::NotConnected(message.to_owned());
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
    fn certificates_that_are_not_accepted_give_the_reason() {
        let expired = "an encrypted connection to it is not possible: certificate has expired";
        let expired = HttpProblem::Other(expired.into());
        assert_eq!(problem(CertificateError::Expired), expired);
        let named = problem(CertificateError::NotValidForName);
        assert!(matches!(named, HttpProblem::Other(text) if text.contains("a.test")));
    }

    // [PRG-16]
    #[test]
    fn a_server_that_closes_during_the_handshake_closed_the_connection() {
        let closed = of_handshake(&io::ErrorKind::UnexpectedEof.into(), "a.test");
        assert!(matches!(closed, HttpProblem::NotConnected(_)));
    }
}
