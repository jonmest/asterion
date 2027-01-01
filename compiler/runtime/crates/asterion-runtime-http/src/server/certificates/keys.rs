//! Certificates and keys in PEM files, of a server and of a client that presents a certificate
//! (PRG-16, PRG-18), and what is wrong with files that cannot be used.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, SystemTime};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{Error, InconsistentKeys, RootCertStore};

use super::names;
use crate::problems::HttpProblem;
use crate::shapes::TlsKeys;

/// A file that cannot be read, or has not in it what it should have.
fn unreadable(what: &str, path: &str) -> HttpProblem {
    HttpProblem::Other(format!("the {what} `{path}` cannot be read"))
}

/// What the first and the last line of a block in a PEM file begin with, and what both end with.
const BEGIN: &[u8] = b"-----BEGIN ";
const END: &[u8] = b"-----END ";
const DASHES: &[u8] = b"-----";

/// Whether every block of a PEM file has an end, unlike in a file that is not written whole. The
/// reader of `rustls-pki-types` leaves out a last line that is a part of the first one of a block.
fn is_whole(content: &[u8]) -> bool {
    let mut open = None;
    let mut last: &[u8] = &[];
    let lines = content.split(|byte| matches!(byte, b'\n' | b'\r'));
    for line in lines {
        last = line.trim_ascii_end();
        if let Some(rest) = last.strip_prefix(BEGIN) {
            let label = rest.strip_suffix(DASHES);
            if label.is_none() || open.is_some() {
                return false;
            }
            open = label;
        } else if let Some(rest) = last.strip_prefix(END) {
            if open.is_none() || rest.strip_suffix(DASHES) != open {
                return false;
            }
            open = None;
        }
    }
    open.is_none() && (last.is_empty() || !BEGIN.starts_with(last))
}

/// What a file looked like when it was read: its size, modification time, and inode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stamp {
    Absent,
    Present {
        len: u64,
        modified: Option<SystemTime>,
        inode: u64,
        device: u64,
    },
}

/// The stamp of the file at `path`.
pub(crate) fn stamp(path: &str) -> Stamp {
    match fs::metadata(path) {
        Ok(metadata) => Stamp::Present {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            inode: metadata.ino(),
            device: metadata.dev(),
        },
        Err(_) => Stamp::Absent,
    }
}

/// What the files of a certificate and its key looked like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyStamps {
    certificate: Stamp,
    key: Stamp,
}

impl KeyStamps {
    /// The stamps of the files `keys`.
    pub(crate) fn read(keys: &TlsKeys) -> KeyStamps {
        KeyStamps {
            certificate: stamp(&keys.certificate),
            key: stamp(&keys.key),
        }
    }
}

/// Whether one of the files changed less than `limit` ago, so that somebody may still write it.
pub(in crate::server) fn changed_lately<'path>(
    paths: impl IntoIterator<Item = &'path str>,
    limit: Duration,
) -> bool {
    paths.into_iter().any(|path| {
        let changed = fs::metadata(path).and_then(|found| found.modified());
        changed.is_ok_and(|changed| {
            let age = SystemTime::now().duration_since(changed);
            age.unwrap_or_else(|error| error.duration()) < limit
        })
    })
}

/// The certificates in the content of a file, at least one.
fn certificates(
    path: &str,
    content: Option<&[u8]>,
) -> Result<Vec<CertificateDer<'static>>, HttpProblem> {
    let content = content.ok_or_else(|| unreadable("certificate", path))?;
    let found: Result<Vec<_>, _> = CertificateDer::pem_slice_iter(content).collect();
    let are_whole = |found: &[CertificateDer<'_>]| found.iter().all(|der| names::is_one_value(der));
    match found {
        Ok(found) if !found.is_empty() && is_whole(content) && are_whole(&found) => Ok(found),
        Ok(_) | Err(_) => Err(unreadable("certificate", path)),
    }
}

/// The certificates in a file, as roots that other certificates must lead to.
pub(crate) fn roots(path: &str, content: Option<&[u8]>) -> Result<RootCertStore, HttpProblem> {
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
    #[cfg(test)]
    pub(crate) fn of_contents(certificate: &[u8], key: &[u8]) -> KeyFiles {
        KeyFiles {
            certificate: Some(certificate.to_vec()),
            key: Some(key.to_vec()),
        }
    }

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
        let content = self.key.as_deref().filter(|content| is_whole(content));
        let content = content.ok_or_else(unreadable)?;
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
        return HttpProblem::Other(format!(
            "the key in `{key}` is not the one for the certificate in `{certificate}`"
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
