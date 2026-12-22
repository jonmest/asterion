//! What goes into an image besides the executable: the files that the package names, and the root
//! certificates of the machine that builds. And the commit that the image is of.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::path::{Path, PathBuf};

use crate::build::image::tar::{Item, Kind};
use crate::disk;
use crate::packages::git::{GitError, Own};

/// The folder that the program is started in, and that the files of the package are in.
pub(super) const FOLDER: &str = "app";

/// Where a native program looks for root certificates.
const CERTIFICATES: &str = "etc/ssl/certs/ca-certificates.crt";

/// The variable that names a file with root certificates, for a native program as for OpenSSL.
const NAMED: &str = "SSL_CERT_FILE";

/// Where the systems of Linux keep their root certificates in one file, as the runtime library
/// looks for them.
const USUAL: [&str; 5] = [
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
    "/etc/ssl/cert.pem",
];

/// Why an image cannot have what it needs.
#[derive(Debug)]
pub(super) enum ContentError {
    /// A file that `[image]` names is not there, or cannot be read.
    File { path: PathBuf, error: io::Error },
    /// A link that leads out of the folder of the package, or to a folder.
    Link(PathBuf),
    /// The machine has no root certificates.
    NoCertificates,
    /// The file that `SSL_CERT_FILE` names has none.
    NotCertificates(PathBuf),
}

impl Display for ContentError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { path, error } => write!(
                f,
                "cannot read {}, which `files` of `[image]` names: {error}",
                path.display()
            ),
            Self::Link(path) => write!(
                f,
                "{} is a link to something that is no file of the package: an image takes only \
                 files of the package along",
                path.display()
            ),
            Self::NoCertificates => write!(
                f,
                "this program can open connections with TLS, and this machine has no root \
                 certificates for its image: install the package `ca-certificates`, or name a file \
                 with them in `{NAMED}`"
            ),
            Self::NotCertificates(path) => write!(
                f,
                "cannot read root certificates from {}, which `{NAMED}` names",
                path.display()
            ),
        }
    }
}

/// The files that `named` lists in the folder of the package.
pub(super) fn files(package: &Path, named: &[String]) -> Result<Vec<Item>, ContentError> {
    let failed = |path: &Path| {
        let path = path.to_owned();
        move |error| ContentError::File { path, error }
    };
    let root = disk::full_path(package).map_err(failed(package))?;
    let mut items = Vec::new();
    for name in named {
        let from = package.join(name);
        let found = if disk::is_folder(&from) {
            disk::all_files(&from).map_err(failed(&from))?
        } else {
            vec![from]
        };
        for file in found {
            let full = disk::full_path(&file).map_err(failed(&file))?;
            if !full.starts_with(&root) || disk::is_folder(&full) {
                return Err(ContentError::Link(file));
            }
            let inside = file.strip_prefix(package).unwrap_or(&file);
            let parts: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
            items.push(Item {
                path: format!("{FOLDER}/{}", parts.join("/")),
                kind: Kind::File(disk::read(&file).map_err(failed(&file))?),
            });
        }
    }
    Ok(items)
}

/// Root certificates.
pub(super) struct Certificates {
    /// The file of this machine that they are from.
    pub(super) from: PathBuf,
    pub(super) item: Item,
}

/// The root certificates of this machine.
pub(super) fn certificates() -> Result<Certificates, ContentError> {
    let read = |from: PathBuf| {
        let content = disk::read(&from).ok()?;
        let content = only_certificates(&String::from_utf8_lossy(&content));
        (!content.is_empty()).then(|| Certificates {
            from,
            item: Item {
                path: CERTIFICATES.to_owned(),
                kind: Kind::File(content.into_bytes()),
            },
        })
    };
    if let Some(named) = disk::variable(NAMED).filter(|named| !named.is_empty()) {
        let named = PathBuf::from(named);
        return read(named.clone()).ok_or(ContentError::NotCertificates(named));
    }
    let mut usual = USUAL.into_iter().map(PathBuf::from);
    usual.find_map(read).ok_or(ContentError::NoCertificates)
}

/// The certificates in `text`, without what else is in it. A private key is often in the same file,
/// and everybody who has an image can read it.
fn only_certificates(text: &str) -> String {
    const START: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    let mut found = String::new();
    for part in text.split(START).skip(1) {
        if let Some((inside, _)) = part.split_once(END) {
            found.push_str(START);
            found.push_str(inside);
            found.push_str(END);
            found.push('\n');
        }
    }
    found
}

/// The state of the repository around a package.
pub(super) enum Commit {
    /// There is no repository, or it has no commit yet.
    None,
    /// Files differ from the last commit, so the image is of no commit.
    Changed,
    /// The last commit, which has every file.
    Id(String),
}

/// The commit of the repository around the folder `package`.
pub(super) fn commit(package: &Path) -> Commit {
    let state = |own: Own| -> Result<Commit, GitError> {
        let id = own.last_commit()?;
        let is_committed = own.uncommitted()?.is_empty();
        Ok(if is_committed {
            Commit::Id(id)
        } else {
            Commit::Changed
        })
    };
    // Without Git or a repository, there is no commit to name.
    Own::around(package).and_then(state).unwrap_or(Commit::None)
}
