//! Web servers that speak TLS (PRG-18): the keys, whose files the server looks at again, and
//! connections that speak HTTP/2 or HTTP/1.1, as the client chose during the handshake. The server
//! speaks TLS 1.2 and 1.3, and asks clients for certificates if its settings say so.

use std::fs;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_io::notices::{Notice, Notices};
use asterion_runtime_io::{race, tls};
use rustls::server::{ServerConfig, WebPkiClientVerifier};
use tokio::io::{self, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::{task, time};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;

use super::arrived::{Arrival, Peer};

use super::certificates::keys::{self, KeyFiles, KeyStamps, Stamp};
use super::certificates::names;
use super::certificates::refused;
use super::limits::idle;
use super::servers::{self, Around};
use crate::problems::HttpProblem;
use crate::shapes::{Clients, Tls, TlsKeys};

/// How long a connection may take for its handshake: then it is closed.
const HANDSHAKE: Duration = Duration::from_secs(10);

/// How long a client whose handshake failed may take to read why.
const REFUSING: Duration = Duration::from_secs(1);

/// How long the server uses its keys before it looks at their files again.
const LOOKING_AGAIN: Duration = Duration::from_secs(1);

/// The keys of a server, and the settings of TLS made from them.
pub(crate) struct Keys {
    tls: Tls,
    kept: Mutex<Kept>,
    /// Where the server says what goes on.
    notices: Arc<Notices>,
}

/// What the files of a server had in them, and the settings of TLS that the server uses.
struct Kept {
    acceptor: TlsAcceptor,
    files: Files,
    /// What the files looked like when `files` was read.
    stamps: Stamps,
    /// When the server looked at the files.
    looked: Instant,
}

/// What is in the files of a server.
#[derive(PartialEq, Eq)]
struct Files {
    keys: KeyFiles,
    /// The roots of the certificates of clients, if the server asks for them and the file can be
    /// read.
    roots: Option<Vec<u8>>,
}

impl Files {
    fn read(tls: &Tls) -> Files {
        Files {
            keys: KeyFiles::read(&tls.keys),
            roots: tls.clients.roots().and_then(|path| fs::read(path).ok()),
        }
    }
}

/// What the files of a server looked like when they were read last.
#[derive(PartialEq, Eq)]
struct Stamps {
    keys: KeyStamps,
    roots: Stamp,
}

impl Stamps {
    fn read(tls: &Tls) -> Stamps {
        Stamps {
            keys: KeyStamps::read(&tls.keys),
            roots: tls.clients.roots().map_or(Stamp::Absent, keys::stamp),
        }
    }
}

/// Reads the certificates and the key of a server, and the roots of its clients, from their files,
/// and checks that the key belongs to the first certificate.
pub(crate) fn keys(tls: &Tls, notices: &Arc<Notices>) -> Result<Keys, HttpProblem> {
    let stamps = Stamps::read(tls);
    let files = Files::read(tls);
    let acceptor = acceptor(tls, &files)?;
    let kept = Kept {
        acceptor,
        files,
        stamps,
        looked: Instant::now(),
    };
    Ok(Keys {
        tls: tls.clone(),
        kept: Mutex::new(kept),
        notices: Arc::clone(notices),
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
    /// with those that it has, and says so once for each change. A file that changed a moment ago
    /// may not be written to its end, so it is left for the next time.
    fn look_again(&self) {
        let stamps = Stamps::read(&self.tls);
        if self.kept().stamps == stamps {
            return;
        }
        let files = Files::read(&self.tls);
        if self.kept().files == files {
            self.kept().stamps = stamps;
            return;
        }
        let TlsKeys { certificate, key } = &self.tls.keys;
        let mut paths = vec![certificate.as_str(), key.as_str()];
        paths.extend(self.tls.clients.roots());
        if keys::changed_lately(paths, LOOKING_AGAIN) {
            return;
        }
        let made = acceptor(&self.tls, &files);
        let mut kept = self.kept();
        kept.files = files;
        kept.stamps = stamps;
        match made {
            Ok(acceptor) => kept.acceptor = acceptor,
            Err(problem) => {
                let message = "the new certificate of a server cannot be used, so it keeps the old \
                               one";
                let notice = Notice::error("", message).with("certificate", certificate.as_str());
                self.notices.say(notice.with("reason", problem.message()));
            }
        }
    }
}

/// The settings of TLS for what is in the files of a server, or why they cannot be used.
fn acceptor(tls: &Tls, files: &Files) -> Result<TlsAcceptor, HttpProblem> {
    let config = config(tls, files)?;
    Ok(TlsAcceptor::from(config))
}

/// The settings of TLS, with a new ticketer so that sessions from older keys are not resumed.
fn config(tls: &Tls, files: &Files) -> Result<Arc<ServerConfig>, HttpProblem> {
    let pair = files.keys.pair(&tls.keys)?;
    let provider = tls::provider();
    let builder = ServerConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(|error| HttpProblem::Other(error.to_string()))?;
    let builder = match tls.clients.roots() {
        None => builder.with_no_client_auth(),
        Some(path) => {
            let roots = Arc::new(keys::roots(path, files.roots.as_deref())?);
            let checking = WebPkiClientVerifier::builder_with_provider(roots, provider);
            let checking = if matches!(tls.clients, Clients::Optional(_)) {
                checking.allow_unauthenticated()
            } else {
                checking
            };
            let checking = checking.build();
            builder.with_client_cert_verifier(
                checking.map_err(|error| HttpProblem::Other(error.to_string()))?,
            )
        }
    };
    let config = builder.with_single_cert(pair.chain, pair.private);
    let mut config = config.map_err(|error| keys::refused(&error, &tls.keys))?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    config.ticketer = rustls::crypto::ring::Ticketer::new()
        .map_err(|error| HttpProblem::Other(error.to_string()))?;
    Ok(Arc::new(config))
}

/// The most bytes that are read of a client whose handshake failed.
const REST: u64 = 64 * 1024;

/// Ends a connection whose handshake failed, after the alert that says why: what the client sent
/// meanwhile is read first, because the system would otherwise throw the alert away.
async fn refuse(mut stream: TcpStream) {
    if stream.shutdown().await.is_ok() {
        let mut rest = stream.take(REST);
        let mut nowhere = io::sink();
        let read = io::copy(&mut rest, &mut nowhere);
        drop(time::timeout(REFUSING, read).await);
    }
}

/// The name in the certificate that a client presented, which rustls has checked.
pub(crate) fn client_name(secure: &TlsStream<TcpStream>) -> Option<String> {
    let certificate = secure.get_ref().1.peer_certificates()?.first()?;
    names::common_name(certificate)
}

/// The handshake of a connection, or `None` if it does not end in time or the client does not speak
/// TLS.
pub(crate) async fn accept(keys: Arc<Keys>, stream: TcpStream) -> Option<TlsStream<TcpStream>> {
    drop(stream.set_nodelay(true));
    let accepting = Arc::clone(&keys).current().await;
    let accepting = accepting.accept(stream).into_fallible();
    match time::timeout(HANDSHAKE, accepting).await {
        Ok(Ok(secure)) => Some(secure),
        Ok(Err((error, stream))) => {
            refused::note(&keys.notices, &error, &stream);
            refuse(stream).await;
            None
        }
        Err(_) => None,
    }
}

/// Answers the requests of one connection over TLS, with HTTP/2 or HTTP/1.1. A connection that does
/// not finish its handshake in time, or is not new any more when the server ends, or does not speak TLS, is closed.
pub(crate) fn serve(
    keys: &Arc<Keys>,
    stream: TcpStream,
    from: Arc<str>,
    arrival: Arc<Arrival>,
    around: Around,
) -> impl Future<Output = ()> + use<> {
    let keys = Arc::clone(keys);
    let began = Instant::now();
    async move {
        let accepted = {
            let asked = around.finishing.end().asked_on(|| Some(began.elapsed()));
            let over = race::either(asked, around.seat.leaves());
            race::unless(accept(keys, stream), over).await
        };
        let Some(secure) = accepted.flatten() else {
            return;
        };
        let peer = Arc::new(Peer::new(from, client_name(&secure)));
        let http2 = secure.get_ref().1.alpn_protocol() == Some(b"h2");
        if !http2 {
            servers::serve_http1(secure, peer, arrival, around).await;
            return;
        }
        idle::serve_http2(secure, peer, arrival, around).await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, ServerName};
    use rustls::version::TLS13;
    use rustls::{ClientConfig, ClientConnection, HandshakeKind, RootCertStore, ServerConnection};

    use super::{Files, config};
    use asterion_runtime_io::tls;

    use crate::server::certificates::keys::KeyFiles;
    use crate::shapes::{Clients, Tls, TlsKeys};

    macro_rules! file {
        ($name:literal) => {
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../crates/asterion-cli/tests/it/files/conformance/certificates/",
                $name
            ))
        };
    }

    fn server_config() -> Arc<rustls::ServerConfig> {
        let tls = Tls {
            keys: TlsKeys {
                certificate: "cert.pem".to_owned(),
                key: "key.pem".to_owned(),
            },
            clients: Clients::NotAsked,
        };
        let files = Files {
            keys: KeyFiles::of_contents(file!("localhost.pem"), file!("key.pem")),
            roots: None,
        };
        config(&tls, &files).unwrap()
    }

    fn client_config() -> Arc<ClientConfig> {
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(CertificateDer::from_pem_slice(file!("root.pem")));
        let builder = ClientConfig::builder_with_provider(tls::provider())
            .with_protocol_versions(&[&TLS13])
            .unwrap();
        Arc::new(builder.with_root_certificates(roots).with_no_client_auth())
    }

    fn handshake(
        client_config: &Arc<ClientConfig>,
        server_config: &Arc<rustls::ServerConfig>,
    ) -> HandshakeKind {
        let name = ServerName::try_from("localhost").unwrap();
        let mut client = ClientConnection::new(Arc::clone(client_config), name).unwrap();
        let mut server = ServerConnection::new(Arc::clone(server_config)).unwrap();
        loop {
            let (mut to_server, mut to_client) = (Vec::new(), Vec::new());
            while client.wants_write() {
                client.write_tls(&mut to_server).unwrap();
            }
            let mut arrived = to_server.as_slice();
            while !arrived.is_empty() {
                server.read_tls(&mut arrived).unwrap();
                server.process_new_packets().unwrap();
            }
            while server.wants_write() {
                server.write_tls(&mut to_client).unwrap();
            }
            let mut arrived = to_client.as_slice();
            while !arrived.is_empty() {
                client.read_tls(&mut arrived).unwrap();
                client.process_new_packets().unwrap();
            }
            if to_server.is_empty() && to_client.is_empty() {
                break;
            }
        }
        client.handshake_kind().unwrap()
    }

    // [PRG-18]
    #[test]
    fn a_server_resumes_tls_sessions_with_tickets() {
        let client = client_config();
        let server = server_config();
        assert_eq!(handshake(&client, &server), HandshakeKind::Full);
        assert_eq!(handshake(&client, &server), HandshakeKind::Resumed);
    }
}
