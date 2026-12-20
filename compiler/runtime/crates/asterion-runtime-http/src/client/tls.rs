//! TLS for `https` URLs with rustls (PRG-16). The certificate of the server and its names are
//! always checked, against the root certificates of the system, which are read once: from the
//! file that `SSL_CERT_FILE` names or the folders of `SSL_CERT_DIR` if either is set, as OpenSSL
//! and curl do, or else from the usual places of the system. The client offers HTTP/2 and
//! HTTP/1.1, and the server chooses.

use std::io;
use std::sync::{Arc, OnceLock};

use rustls::client::ClientConfig;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::ServerName;
use rustls::{CertificateError, RootCertStore};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::problems::HttpProblem;

/// The settings of every TLS connection of the client, or why there are none.
static CONFIG: OnceLock<Result<Arc<ClientConfig>, HttpProblem>> = OnceLock::new();

/// The settings of TLS, made the first time they are needed.
pub(super) fn config() -> Result<Arc<ClientConfig>, HttpProblem> {
    let made = CONFIG.get_or_init(|| {
        let roots = roots()?;
        let provider = Arc::new(aws_lc_rs::default_provider());
        let builder = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| no_answer(&error.to_string()))?;
        let mut config = builder.with_root_certificates(roots).with_no_client_auth();
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(Arc::new(config))
    });
    made.clone()
}

/// The root certificates that the certificates of servers must lead to.
fn roots() -> Result<RootCertStore, HttpProblem> {
    let found = rustls_native_certs::load_native_certs();
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(found.certs);
    if roots.is_empty() {
        let reasons: Vec<String> = found.errors.iter().map(ToString::to_string).collect();
        return Err(no_answer(&format!(
            "no root certificates were found{}{}; name a file of them in SSL_CERT_FILE",
            if reasons.is_empty() { "" } else { ": " },
            reasons.join(", ")
        )));
    }
    Ok(roots)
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
        return no_answer(&of_certificate(certificate, host));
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

/// What is wrong with the certificate of a server, in the words of Node where it has them.
fn of_certificate(error: &CertificateError, host: &str) -> String {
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
    if matches!(
        error,
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
    ) {
        return format!("Hostname/IP does not match certificate's altnames: {host} is not one");
    }
    format!("the certificate was not accepted: {error}")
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
