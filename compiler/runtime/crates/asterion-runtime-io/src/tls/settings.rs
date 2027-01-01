//! TLS for connections that this program opens, with rustls. The certificate of the server and its
//! names are always checked, against the root certificates of the system, which are read once: from
//! the file that `SSL_CERT_FILE` names or the folders of `SSL_CERT_DIR` if either is set, as
//! OpenSSL and curl do, or else from the usual places of the system. The clients of HTTP and of
//! databases have the same settings.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::sync::{Arc, OnceLock};

use rustls::client::{ClientConfig, WantsClientCert};
use rustls::crypto::{CryptoProvider, ring};
use rustls::pki_types::ServerName;
use rustls::{CertificateError, ConfigBuilder, RootCertStore};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use super::mixed;

/// Why there is no encrypted connection, as text for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsProblem(pub String);

impl Display for TlsProblem {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The cryptography of every TLS connection of this program, as client and as server: that of
/// `ring`, and before its key exchanges the one that a quantum computer cannot undo. A client
/// offers them in this order, and a server takes the first one of the client that is in it.
#[must_use]
pub fn provider() -> Arc<CryptoProvider> {
    static PROVIDER: OnceLock<Arc<CryptoProvider>> = OnceLock::new();
    Arc::clone(PROVIDER.get_or_init(|| {
        let mut provider = ring::default_provider();
        provider.kx_groups.insert(0, mixed::X25519MLKEM768);
        Arc::new(provider)
    }))
}

/// The settings of TLS before they say whether the client presents a certificate.
///
/// # Errors
/// There are no root certificates.
pub fn builder() -> Result<ConfigBuilder<ClientConfig, WantsClientCert>, TlsProblem> {
    builder_with(roots()?)
}

/// The same with other root certificates than those of the system.
///
/// # Errors
/// The versions of TLS do not fit the cryptography, which is a mistake of this crate.
pub fn builder_with(
    roots: Arc<RootCertStore>,
) -> Result<ConfigBuilder<ClientConfig, WantsClientCert>, TlsProblem> {
    let builder = ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|error| TlsProblem(error.to_string()))?;
    Ok(builder.with_root_certificates(roots))
}

/// The root certificates of the system, to which the certificates of servers must lead.
///
/// # Errors
/// There are none.
pub fn roots() -> Result<Arc<RootCertStore>, TlsProblem> {
    static ROOTS: OnceLock<Result<Arc<RootCertStore>, TlsProblem>> = OnceLock::new();
    ROOTS.get_or_init(|| read_roots().map(Arc::new)).clone()
}

fn read_roots() -> Result<RootCertStore, TlsProblem> {
    let found = rustls_native_certs::load_native_certs();
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(found.certs);
    if roots.is_empty() {
        let reasons: Vec<String> = found.errors.iter().map(ToString::to_string).collect();
        return Err(TlsProblem(format!(
            "no root certificates were found{}{}; set SSL_CERT_FILE to a file with them",
            if reasons.is_empty() { "" } else { ": " },
            reasons.join(", ")
        )));
    }
    Ok(roots)
}

/// Makes `stream` a TLS connection to `host`, without a certificate of this program.
pub(crate) async fn connect(
    host: &str,
    stream: TcpStream,
) -> Result<TlsStream<TcpStream>, TlsProblem> {
    static CONFIG: OnceLock<Result<Arc<ClientConfig>, TlsProblem>> = OnceLock::new();
    let config = CONFIG.get_or_init(|| Ok(Arc::new(builder()?.with_no_client_auth())));
    let name = ServerName::try_from(host.to_owned()).map_err(|_| {
        TlsProblem(format!(
            "`{host}` is not a name that a certificate can have"
        ))
    })?;
    let connected = TlsConnector::from(config.clone()?)
        .connect(name, stream)
        .await;
    connected.map_err(|error| of_handshake(&error, host))
}

/// The problem of a handshake that failed.
fn of_handshake(error: &io::Error, host: &str) -> TlsProblem {
    let inner = error.get_ref().and_then(|inner| inner.downcast_ref());
    TlsProblem(match inner {
        Some(rustls::Error::InvalidCertificate(certificate)) => of_certificate(certificate, host),
        // What does not speak TLS answers something else, or nothing.
        Some(rustls::Error::InvalidMessage(_)) => "the server does not speak TLS".to_owned(),
        Some(_) | None if error.kind() == io::ErrorKind::UnexpectedEof => {
            "the server closed the connection before it was encrypted".to_owned()
        }
        Some(_) | None => error.to_string(),
    })
}

/// What is wrong with the certificate of a server, in the words of Node where it has them.
#[must_use]
pub fn of_certificate(error: &CertificateError, host: &str) -> String {
    if matches!(
        error,
        CertificateError::Expired | CertificateError::ExpiredContext { .. }
    ) {
        return "certificate has expired".to_owned();
    }
    if matches!(
        error,
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. }
    ) {
        return "certificate is not yet valid".to_owned();
    }
    if matches!(error, CertificateError::UnknownIssuer) {
        return "unable to verify the first certificate".to_owned();
    }
    // Its authority has the name of a root, and another key, as after the authority was made again.
    if matches!(error, CertificateError::BadSignature) {
        return "certificate signature failure".to_owned();
    }
    if matches!(
        error,
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
    ) {
        return format!("Hostname/IP does not match certificate's altnames: {host} is not one");
    }
    format!("the certificate was not accepted: {error}")
}
