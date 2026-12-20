//! Web servers that speak TLS (PRG-18): the keys, read once when the server starts to listen, and
//! connections that speak HTTP/2 or HTTP/1.1, as the client chose during the handshake. The server
//! speaks TLS 1.2 and 1.3 and does not ask clients for certificates.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use hyper::server::conn::http2;
use hyper::service::service_fn;
use rustls::crypto::ring;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::ServerConfig;
use rustls::{Error, InconsistentKeys};
use tokio::net::TcpStream;
use tokio::time;
use tokio_rustls::TlsAcceptor;

use super::arrived::{self, Arrival};
use super::servers;
use crate::executor::Reactor;
use crate::io::Io;
use crate::problems::HttpProblem;
use crate::timer;

/// How long a connection may take for its handshake: then it is closed.
const HANDSHAKE: Duration = Duration::from_secs(10);

/// The settings of TLS of a server, with its keys.
#[derive(Clone)]
pub(crate) struct Keys(TlsAcceptor);

/// Reads the certificates and the key of a server from two PEM files, and checks that the key
/// belongs to the first certificate.
pub(crate) fn keys(certificate: &str, key: &str) -> Result<Keys, HttpProblem> {
    let unreadable = |what: &str, path: &str| {
        HttpProblem::NoAnswer(format!("the {what} `{path}` cannot be read"))
    };
    let chain: Result<Vec<CertificateDer<'static>>, _> = CertificateDer::pem_file_iter(certificate)
        .map_err(|_| unreadable("certificate", certificate))?
        .collect();
    let chain = chain.map_err(|_| unreadable("certificate", certificate))?;
    if chain.is_empty() {
        return Err(unreadable("certificate", certificate));
    }
    let private = PrivateKeyDer::from_pem_file(key).map_err(|_| unreadable("key", key))?;
    let provider = Arc::new(ring::default_provider());
    let builder = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| HttpProblem::NoAnswer(error.to_string()))?;
    let config = builder
        .with_no_client_auth()
        .with_single_cert(chain, private)
        .map_err(|error| {
            if matches!(
                error,
                Error::InconsistentKeys(InconsistentKeys::KeyMismatch)
            ) {
                let message =
                    format!("the key `{key}` does not belong to the certificate `{certificate}`");
                HttpProblem::NoAnswer(message)
            } else if matches!(
                error,
                Error::InvalidCertificate(_) | Error::NoCertificatesPresented
            ) {
                unreadable("certificate", certificate)
            } else {
                unreadable("key", key)
            }
        });
    let mut config = config?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Keys(TlsAcceptor::from(Arc::new(config))))
}

/// Answers the requests of one connection over TLS, with HTTP/2 or HTTP/1.1. A connection that does
/// not finish its handshake in time, or does not speak TLS, is closed.
pub(crate) fn serve(
    keys: &Keys,
    stream: TcpStream,
    from: Arc<str>,
    arrival: Arc<Arrival>,
) -> impl Future<Output = ()> + use<> {
    drop(stream.set_nodelay(true));
    let accepting = keys.0.accept(stream);
    async move {
        let Ok(Ok(secure)) = time::timeout(HANDSHAKE, accepting).await else {
            return;
        };
        let http2 = secure.get_ref().1.alpn_protocol() == Some(b"h2");
        if !http2 {
            servers::serve_http1(secure, from, arrival).await;
            return;
        }
        let service = service_fn(move |request| {
            arrived::arrived(request, Arc::clone(&from), Arc::clone(&arrival))
        });
        let connection = http2::Builder::new(Reactor)
            .timer(timer::Tokio)
            .serve_connection(Io(secure), service);
        drop(connection.await);
    }
}
