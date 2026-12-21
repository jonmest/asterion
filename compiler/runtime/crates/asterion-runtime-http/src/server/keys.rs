//! Certificates and keys in PEM files, of a server and of a client that presents a certificate
//! (PRG-16, PRG-18), and what is wrong with files that cannot be used.

use std::fs;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{Error, InconsistentKeys, RootCertStore};

use crate::problems::HttpProblem;
use crate::shapes::TlsKeys;

/// A file that cannot be read, or has not in it what it should have.
fn unreadable(what: &str, path: &str) -> HttpProblem {
    HttpProblem::NoAnswer(format!("the {what} `{path}` cannot be read"))
}

/// The certificates in the content of a file, at least one.
fn certificates(
    path: &str,
    content: Option<&[u8]>,
) -> Result<Vec<CertificateDer<'static>>, HttpProblem> {
    let content = content.ok_or_else(|| unreadable("certificate", path))?;
    let found: Result<Vec<_>, _> = CertificateDer::pem_slice_iter(content).collect();
    match found {
        Ok(found) if !found.is_empty() => Ok(found),
        Ok(_) | Err(_) => Err(unreadable("certificate", path)),
    }
}

/// The certificates in a file, as roots that other certificates must lead to.
pub(super) fn roots(path: &str, content: Option<&[u8]>) -> Result<RootCertStore, HttpProblem> {
    let mut roots = RootCertStore::empty();
    for certificate in certificates(path, content)? {
        let added = roots.add(certificate);
        added.map_err(|_| unreadable("certificate", path))?;
    }
    Ok(roots)
}

/// What is in the files of a certificate and its key, or nothing for a file that cannot be read.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct KeyFiles {
    certificate: Option<Vec<u8>>,
    key: Option<Vec<u8>>,
}

/// A certificate, followed by those that lead from it to a root, and its private key.
pub(crate) struct Pair {
    pub(crate) chain: Vec<CertificateDer<'static>>,
    pub(crate) private: PrivateKeyDer<'static>,
}

impl KeyFiles {
    pub(crate) fn read(keys: &TlsKeys) -> KeyFiles {
        KeyFiles {
            certificate: fs::read(&keys.certificate).ok(),
            key: fs::read(&keys.key).ok(),
        }
    }

    /// The certificates and the key in the files `keys`.
    pub(crate) fn pair(&self, keys: &TlsKeys) -> Result<Pair, HttpProblem> {
        let chain = certificates(&keys.certificate, self.certificate.as_deref())?;
        let unreadable = || unreadable("key", &keys.key);
        let content = self.key.as_deref().ok_or_else(unreadable)?;
        let private = PrivateKeyDer::from_pem_slice(content).map_err(|_| unreadable())?;
        Ok(Pair { chain, private })
    }
}

/// Why rustls refused the certificates and the key in the files `keys`.
pub(crate) fn refused(error: &Error, keys: &TlsKeys) -> HttpProblem {
    let TlsKeys { certificate, key } = keys;
    if matches!(
        error,
        Error::InconsistentKeys(InconsistentKeys::KeyMismatch)
    ) {
        return HttpProblem::NoAnswer(format!(
            "the key `{key}` does not belong to the certificate `{certificate}`"
        ));
    }
    if matches!(
        error,
        Error::InvalidCertificate(_) | Error::NoCertificatesPresented
    ) {
        return unreadable("certificate", certificate);
    }
    unreadable("key", key)
}
