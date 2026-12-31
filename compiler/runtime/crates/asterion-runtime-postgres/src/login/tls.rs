//! TLS for connections to Postgres. The certificate of the server and its name are checked, unless
//! the address says `sslmode=no-verify`: against the authorities of the system, or only those of the
//! file that the address names.

use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use asterion_runtime_database::{DAY, Day, Problem};
use asterion_runtime_io::tls;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{self, WebPkiServerVerifier};
use rustls::crypto::{self, CryptoProvider};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme,
    version,
};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use super::certificate;
use crate::address::{Encryption, Identity, Roots, Target, Versions};

/// Checks the certificate of a server.
#[derive(Debug)]
struct Checker {
    provider: Arc<CryptoProvider>,
    /// The check against the authorities, or `None` if any certificate will do.
    against: Option<Arc<WebPkiServerVerifier>>,
    /// The certificates of the file, one of which can be that of the server itself.
    own: Vec<CertificateDer<'static>>,
}

/// The settings of TLS for a database. The files are read for each connection, because others
/// change them while the program runs.
pub(super) fn config(target: &Target) -> Result<Option<Arc<ClientConfig>>, Problem> {
    static USUAL: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    let (roots, identity) = match &target.encryption {
        Encryption::Off => return Ok(None),
        Encryption::Checked { roots, identity } => (Some(roots), identity.as_ref()),
        Encryption::Unchecked { identity } => (None, identity.as_ref()),
    };
    let is_usual =
        roots == Some(&Roots::System) && identity.is_none() && target.versions == Versions::Usual;
    if is_usual && let Some(usual) = USUAL.get() {
        return Ok(Some(Arc::clone(usual)));
    }
    let made = Arc::new(made(target, roots, identity)?);
    if is_usual {
        USUAL.get_or_init(|| Arc::clone(&made));
    }
    Ok(Some(made))
}

fn made(
    target: &Target,
    roots: Option<&Roots>,
    identity: Option<&Identity>,
) -> Result<ClientConfig, Problem> {
    let provider = tls::provider();
    let checker = checker(Arc::clone(&provider), roots)?;
    let builder = ClientConfig::builder_with_provider(provider);
    let builder = if target.versions == Versions::Newest {
        builder.with_protocol_versions(&[&version::TLS13])
    } else {
        builder.with_safe_default_protocol_versions()
    };
    let builder = builder
        .map_err(|error| Problem::NotConnected(error.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(checker));
    let mut config = match identity {
        None => builder.with_no_client_auth(),
        Some(Identity { certificate, key }) => {
            let certificates = certificates("sslcert", certificate)?;
            let key = PrivateKeyDer::from_pem_file(key).map_err(|_| unread("sslkey", key))?;
            let made = builder.with_client_auth_cert(certificates, key);
            made.map_err(|error| {
                Problem::BadValue(format!(
                    "the key in `sslkey` is not the one for the certificate in `sslcert`: {error}"
                ))
            })?
        }
    };
    // The name of the protocol, which `sslnegotiation=direct` needs.
    config.alpn_protocols = vec![b"postgresql".to_vec()];
    Ok(config)
}

fn checker(provider: Arc<CryptoProvider>, roots: Option<&Roots>) -> Result<Checker, Problem> {
    let mut own = Vec::new();
    let store = match roots {
        None => {
            return Ok(Checker {
                provider,
                against: None,
                own,
            });
        }
        Some(Roots::System) => tls::roots().map_err(|problem| Problem::NotConnected(problem.0))?,
        Some(Roots::File(file)) => {
            own = certificates("sslrootcert", file)?;
            let mut store = RootCertStore::empty();
            store.add_parsable_certificates(own.iter().cloned());
            Arc::new(store)
        }
    };
    let against = WebPkiServerVerifier::builder_with_provider(store, Arc::clone(&provider))
        .build()
        .map_err(|_| Problem::BadValue("`sslrootcert` has no certificate".to_owned()))?;
    Ok(Checker {
        provider,
        against: Some(against),
        own,
    })
}

/// The certificates in a file that a parameter of the address names.
fn certificates(parameter: &str, file: &Path) -> Result<Vec<CertificateDer<'static>>, Problem> {
    let read = CertificateDer::pem_file_iter(file).and_then(Iterator::collect);
    let found: Vec<CertificateDer<'static>> = read.map_err(|_| unread(parameter, file))?;
    if found.is_empty() {
        return Err(unread(parameter, file));
    }
    Ok(found)
}

fn unread(parameter: &str, file: &Path) -> Problem {
    Problem::BadValue(format!(
        "the file `{}` of `{parameter}` in the address cannot be read as PEM",
        file.display()
    ))
}

impl Checker {
    /// Whether this is a certificate of the file itself, as those that a server signs for itself.
    /// The person who wrote the address has trusted exactly it.
    fn is_own(&self, certificate: &CertificateDer<'_>, now: UnixTime) -> bool {
        let is_own = self.own.iter().any(|own| own == certificate);
        let holds = certificate::times(certificate).is_some_and(|(first, last)| {
            let now = written(now);
            first <= now && now <= last
        });
        is_own && holds
    }
}

/// A time as certificates write it.
fn written(time: UnixTime) -> String {
    let seconds = i64::try_from(time.as_secs()).unwrap_or(i64::MAX);
    let day = Duration::from_micros(DAY.unsigned_abs());
    let day = i64::try_from(day.as_secs()).unwrap_or(i64::MAX);
    let date = Day::of(seconds / day);
    let left = seconds % day;
    let clock = format!("{:02}{:02}{:02}", left / 3600, left / 60 % 60, left % 60);
    format!("{:04}{}{clock}Z", date.year, date.rest.replace('-', ""))
}

impl ServerCertVerifier for Checker {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        others: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        status: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let Some(against) = &self.against else {
            return Ok(ServerCertVerified::assertion());
        };
        let checked = against.verify_server_cert(certificate, others, name, status, now);
        let checked = match checked {
            Err(_) if self.is_own(certificate, now) => {
                let parsed = ParsedCertificate::try_from(certificate)?;
                client::verify_server_name(&parsed, name).map(|()| ServerCertVerified::assertion())
            }
            other => other,
        };
        checked.map_err(|error| Error::General(refused(&error, certificate, name)))
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let known = &self.provider.signature_verification_algorithms;
        crypto::verify_tls12_signature(message, certificate, signature, known)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let known = &self.provider.signature_verification_algorithms;
        crypto::verify_tls13_signature(message, certificate, signature, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        let known = &self.provider.signature_verification_algorithms;
        known.supported_schemes()
    }
}

/// Why a certificate is not taken, and what to do about it.
fn refused(error: &Error, certificate: &CertificateDer<'_>, name: &ServerName<'_>) -> String {
    let name = name.to_str();
    let Error::InvalidCertificate(error) = error else {
        return error.to_string();
    };
    if matches!(
        error,
        CertificateError::UnknownIssuer | CertificateError::Other(_)
    ) {
        let signer = certificate::signer(certificate).map(|signer| format!("`{signer}`"));
        return format!(
            "the certificate of the server is signed by {}, which this machine does not trust: \
             write `sslrootcert=<file>` in the address, with the file of the certificate that \
             signed it",
            signer.as_deref().unwrap_or("somebody without a name")
        );
    }
    tls::of_certificate(error, &name)
}

/// Encrypts a connection to the server with this name.
pub(super) async fn encrypted(
    stream: TcpStream,
    name: &str,
    config: Arc<ClientConfig>,
) -> io::Result<TlsStream<TcpStream>> {
    let name = ServerName::try_from(name.to_owned()).map_err(io::Error::other)?;
    TlsConnector::from(config).connect(name, stream).await
}

/// What the login of a connection is bound to, if its certificate has a hash for it.
pub(super) fn end_point(stream: &TlsStream<TcpStream>) -> Option<Vec<u8>> {
    let (_, session) = stream.get_ref();
    certificate::end_point(session.peer_certificates()?.first()?)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rustls::pki_types::UnixTime;

    use super::written;

    // [PRG-128]
    #[test]
    fn a_time_is_written_as_in_a_certificate() {
        let at = |seconds| written(UnixTime::since_unix_epoch(Duration::from_secs(seconds)));
        assert_eq!(at(0), "19700101000000Z");
        assert_eq!(at(1_798_104_600), "20261224093000Z");
    }
}
