//! What a server says when it refuses the certificate of the client. With TLS 1.3 the handshake of
//! the client is over by then, so the refusal comes while a request is on its way, or before it.
//! The connection ends with it, and hyper then often says only that it is closed.

use std::io::{self, IoSlice, Read};
use std::net;
use std::os::fd::AsFd;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_rustls::client::TlsStream;

use super::connections::opening::Refusal;
use crate::problems;

/// A TLS connection of the client that keeps the refusal of the server, if one comes.
pub(super) struct Listening<S> {
    stream: TlsStream<S>,
    refusal: Refusal,
}

impl<S> Listening<S> {
    /// `stream`, and where a refusal will be.
    pub(super) fn new(stream: TlsStream<S>) -> (Listening<S>, Refusal) {
        let refusal: Refusal = Arc::new(OnceLock::new());
        let listening = Listening {
            stream,
            refusal: Arc::clone(&refusal),
        };
        (listening, refusal)
    }

    /// Keeps the refusal in the result of reading, if it is one.
    fn heard<T>(&self, result: Poll<io::Result<T>>) -> Poll<io::Result<T>> {
        if let Poll::Ready(Err(error)) = &result
            && let Some(problem) = problems::of_alert(error)
        {
            // Only the first one counts.
            drop(self.refusal.set(problem));
        }
        result
    }

    /// The result of writing. When it failed, the server may have said why before it closed the
    /// connection, and nobody read it yet.
    fn wrote<T>(&mut self, result: Poll<io::Result<T>>) -> Poll<io::Result<T>>
    where
        S: AsFd,
    {
        if !matches!(result, Poll::Ready(Err(_))) {
            return result;
        }
        match last_words(&mut self.stream) {
            Some(error) => self.heard(Poll::Ready(Err(error))),
            None => result,
        }
    }
}

/// The error of TLS in what came on a connection that can no longer be written. Whatever else came
/// stays there to be read. Tokio may not know yet that something came, so this asks the system.
fn last_words<S: AsFd>(stream: &mut TlsStream<S>) -> Option<io::Error> {
    let (tcp, session) = stream.get_mut();
    let mut tcp = net::TcpStream::from(tcp.as_fd().try_clone_to_owned().ok()?);
    let tcp: &mut dyn Read = &mut tcp;
    loop {
        // Never waits, as the sockets of Tokio do not.
        if session.read_tls(tcp).ok()? == 0 {
            return None;
        }
        if let Err(error) = session.process_new_packets() {
            return Some(io::Error::new(io::ErrorKind::InvalidData, error));
        }
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncRead for Listening<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.stream).poll_read(context, buffer);
        self.heard(result)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin + AsFd> AsyncWrite for Listening<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.stream).poll_write(context, bytes);
        self.wrote(result)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.stream).poll_write_vectored(context, parts);
        self.wrote(result)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.stream).poll_flush(context);
        self.wrote(result)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use asterion_runtime_io::reactor;
    use hyper::Request;
    use hyper::header::HOST;
    use rustls::crypto::ring;
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    use rustls::server::WebPkiClientVerifier;
    use rustls::{ClientConfig, RootCertStore, ServerConfig};
    use tokio::io::AsyncWriteExt;
    use tokio::net::{TcpListener, TcpStream};
    use tokio::time;
    use tokio_rustls::TlsAcceptor;
    use tokio_rustls::client::TlsStream;

    use super::Listening;
    use crate::client::connections::opening;
    use crate::client::tls;
    use crate::outgoing::Outgoing;
    use crate::problems::HttpProblem;

    /// A file of the certificates of the tests of `asterion-cli`.
    macro_rules! file {
        ($name:literal) => {
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../crates/asterion-cli/tests/it/files/conformance/certificates/",
                $name
            ))
        };
    }

    /// The certificate in a PEM file as the only root.
    fn roots(pem: &[u8]) -> Arc<RootCertStore> {
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(CertificateDer::from_pem_slice(pem));
        Arc::new(roots)
    }

    /// A server that requires a certificate and offers `protocol`.
    fn acceptor(protocol: &str) -> Option<TlsAcceptor> {
        let provider = Arc::new(ring::default_provider());
        let clients = roots(file!("clients.pem"));
        let checking = WebPkiClientVerifier::builder_with_provider(clients, Arc::clone(&provider));
        let chain = CertificateDer::from_pem_slice(file!("localhost.pem")).ok()?;
        let key = PrivateKeyDer::from_pem_slice(file!("key.pem")).ok()?;
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .ok()?
            .with_client_cert_verifier(checking.build().ok()?)
            .with_single_cert(vec![chain], key);
        let mut config = config.ok()?;
        config.alpn_protocols = vec![protocol.as_bytes().to_vec()];
        Some(TlsAcceptor::from(Arc::new(config)))
    }

    /// How long both sides leave each other to go on.
    const MOMENT: Duration = Duration::from_millis(100);

    /// A client without a certificate whose handshake is over, with a server that refuses it, and
    /// closes the connection after `open` without reading more.
    async fn refused(protocol: &str, open: Duration) -> Option<TlsStream<TcpStream>> {
        let acceptor = acceptor(protocol)?;
        let listener = TcpListener::bind("127.0.0.1:0").await.ok()?;
        let address = listener.local_addr().ok()?;
        reactor::begin(async move {
            let (stream, _) = listener.accept().await.ok()?;
            let refused = acceptor.accept(stream).into_fallible().await.err();
            time::sleep(open).await;
            drop(refused);
            Some(())
        });
        let mut config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
            .with_safe_default_protocol_versions()
            .ok()?
            .with_root_certificates(roots(file!("root.pem")))
            .with_no_client_auth();
        config.alpn_protocols = vec![protocol.as_bytes().to_vec()];
        let stream = TcpStream::connect(address).await.ok()?;
        tls::connect(Arc::new(config), "localhost", stream)
            .await
            .ok()
    }

    /// The refusal of a server that requires a certificate.
    fn required() -> HttpProblem {
        let message = "no answer came (the server asks for a certificate of the client)";
        HttpProblem::Other(message.to_owned())
    }

    // [PRG-16]
    #[test]
    fn a_refusal_that_comes_before_the_request_is_the_problem_of_the_request() {
        for protocol in ["h2", "http/1.1"] {
            let problem = reactor::tokio().block_on(async {
                let stream = refused(protocol, Duration::from_secs(1)).await?;
                let mut connection = opening::over_tls(stream).await.ok()?;
                time::sleep(MOMENT).await;
                let request = Request::builder().uri("/").header(HOST, "localhost");
                let request = request.body(Outgoing::Whole(None)).ok()?;
                let sent = connection.send(request).await;
                sent.err().map(|unanswered| unanswered.problem)
            });
            assert_eq!(problem, Some(required()), "{protocol}");
        }
    }

    // [PRG-16]
    #[test]
    fn a_refusal_is_read_when_writing_fails_first() {
        let refusal = reactor::tokio().block_on(async {
            let (mut stream, refusal) = Listening::new(refused("h2", MOMENT).await?);
            // The server closes the connection before it reads this, so the system resets it.
            for _ in 0..10 {
                if stream.write_all(b"unread").await.is_err() || stream.flush().await.is_err() {
                    break;
                }
                time::sleep(MOMENT).await;
            }
            refusal.get().cloned()
        });
        assert_eq!(refusal, Some(required()));
    }
}
