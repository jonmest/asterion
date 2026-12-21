//! Web servers that speak TLS (PRG-18): the keys, whose files the server looks at again, and
//! connections that speak HTTP/2 or HTTP/1.1, as the client chose during the handshake. The server
//! speaks TLS 1.2 and 1.3 and does not ask clients for certificates.

use std::fs;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rustls::crypto::ring;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::ServerConfig;
use rustls::{Error, InconsistentKeys};
use tokio::net::TcpStream;
use tokio::{task, time};
use tokio_rustls::TlsAcceptor;

use super::arrived::Arrival;
use super::{idle, servers};
use crate::problems::HttpProblem;
use crate::shapes::Tls;

/// How long a connection may take for its handshake: then it is closed.
const HANDSHAKE: Duration = Duration::from_secs(10);

/// How long the server uses its keys before it looks at their files again.
const LOOKING_AGAIN: Duration = Duration::from_secs(1);

/// The keys of a server, and the settings of TLS made from them.
pub(crate) struct Keys {
    tls: Tls,
    kept: Mutex<Kept>,
}

/// What the files of a server had in them, and the settings of TLS that the server uses.
struct Kept {
    acceptor: TlsAcceptor,
    files: Files,
    /// When the server looked at the files.
    looked: Instant,
}

/// What is in the files of a server, or nothing for a file that cannot be read.
#[derive(PartialEq, Eq)]
struct Files {
    certificate: Option<Vec<u8>>,
    key: Option<Vec<u8>>,
}

impl Files {
    fn read(tls: &Tls) -> Files {
        Files {
            certificate: fs::read(&tls.certificate).ok(),
            key: fs::read(&tls.key).ok(),
        }
    }
}

/// Reads the certificates and the key of a server from two PEM files, and checks that the key
/// belongs to the first certificate.
pub(crate) fn keys(tls: &Tls) -> Result<Keys, HttpProblem> {
    let files = Files::read(tls);
    let acceptor = acceptor(tls, &files)?;
    let kept = Kept {
        acceptor,
        files,
        looked: Instant::now(),
    };
    Ok(Keys {
        tls: tls.clone(),
        kept: Mutex::new(kept),
    })
}

impl Keys {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The settings of TLS for a new connection. If the server did not look at the files for
    /// `LOOKING_AGAIN`, it does so before, on a thread for work that blocks.
    async fn current(self: Arc<Keys>) -> TlsAcceptor {
        let is_due = {
            let mut kept = self.kept();
            let is_due = kept.looked.elapsed() >= LOOKING_AGAIN;
            if is_due {
                kept.looked = Instant::now();
            }
            is_due
        };
        if is_due {
            let keys = Arc::clone(&self);
            drop(task::spawn_blocking(move || keys.look_again()).await);
        }
        self.kept().acceptor.clone()
    }

    /// Takes the keys in the files if they changed. If they cannot be used, the server goes on
    /// with those that it has, and says so once for each change.
    fn look_again(&self) {
        let files = Files::read(&self.tls);
        if self.kept().files == files {
            return;
        }
        let made = acceptor(&self.tls, &files);
        let mut kept = self.kept();
        kept.files = files;
        match made {
            Ok(acceptor) => kept.acceptor = acceptor,
            Err(problem) => {
                eprintln!(
                    "error: the server goes on with the keys that it has, because {}",
                    problem.message()
                );
            }
        }
    }
}

/// The settings of TLS for what is in the files of a server, or why they cannot be used.
fn acceptor(tls: &Tls, files: &Files) -> Result<TlsAcceptor, HttpProblem> {
    let Tls { certificate, key } = tls;
    let unreadable = |what: &str, path: &str| {
        HttpProblem::NoAnswer(format!("the {what} `{path}` cannot be read"))
    };
    let no_certificate = || unreadable("certificate", certificate);
    let found = files.certificate.as_deref().ok_or_else(no_certificate)?;
    let chain: Result<Vec<_>, _> = CertificateDer::pem_slice_iter(found).collect();
    let chain = chain.map_err(|_| no_certificate())?;
    if chain.is_empty() {
        return Err(no_certificate());
    }
    let no_key = || unreadable("key", key);
    let found = files.key.as_deref().ok_or_else(no_key)?;
    let private = PrivateKeyDer::from_pem_slice(found).map_err(|_| no_key())?;
    let provider = Arc::new(ring::default_provider());
    let builder = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| HttpProblem::NoAnswer(error.to_string()))?;
    let config = builder
        .with_no_client_auth()
        .with_single_cert(chain, private);
    let mut config = config.map_err(|error| {
        if matches!(
            error,
            Error::InconsistentKeys(InconsistentKeys::KeyMismatch)
        ) {
            let message =
                format!("the key `{key}` does not belong to the certificate `{certificate}`");
            return HttpProblem::NoAnswer(message);
        }
        if matches!(
            error,
            Error::InvalidCertificate(_) | Error::NoCertificatesPresented
        ) {
            return no_certificate();
        }
        no_key()
    })?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}

/// Answers the requests of one connection over TLS, with HTTP/2 or HTTP/1.1. A connection that does
/// not finish its handshake in time, or does not speak TLS, is closed.
pub(crate) fn serve(
    keys: &Arc<Keys>,
    stream: TcpStream,
    from: Arc<str>,
    arrival: Arc<Arrival>,
) -> impl Future<Output = ()> + use<> {
    drop(stream.set_nodelay(true));
    let keys = Arc::clone(keys);
    async move {
        let accepting = keys.current().await.accept(stream);
        let Ok(Ok(secure)) = time::timeout(HANDSHAKE, accepting).await else {
            return;
        };
        let http2 = secure.get_ref().1.alpn_protocol() == Some(b"h2");
        if !http2 {
            servers::serve_http1(secure, from, arrival).await;
            return;
        }
        idle::serve_http2(secure, from, arrival).await;
    }
}
