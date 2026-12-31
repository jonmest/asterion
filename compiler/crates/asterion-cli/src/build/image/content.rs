//! What goes into an image besides the executable: the files that the package names, and the root
//! certificates of the machine that builds.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::path::{Path, PathBuf};

use crate::build::image::tar::{Item, Kind};
use crate::disk;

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
                "cannot copy {} into the image, which `files` of `[image]` lists: {error}",
                path.display()
            ),
            Self::Link(path) => write!(
                f,
                "{} is a link to a file outside of the package, and an image can contain only \
                 files of the package: copy the file into the package",
                path.display()
            ),
            Self::NoCertificates => write!(
                f,
                "this program can open connections with TLS, so its image needs root certificates, \
                 and this machine has none: install the package `ca-certificates`, or write the \
                 path of a file with them into `{NAMED}`"
            ),
            Self::NotCertificates(path) => write!(
                f,
                "cannot read root certificates from {}, which `{NAMED}` names",
                path.display()
            ),
        }
    }
}

/// The files of a package that an image takes along.
#[derive(Default)]
pub(super) struct Files {
    pub(super) items: Vec<Item>,
    /// Where they are.
    pub(super) from: Vec<PathBuf>,
    /// The files and folders that were left out, because their names start with `.`.
    pub(super) hidden: Vec<PathBuf>,
}

/// The files that `named` lists in the folder of the package.
pub(super) fn files(package: &Path, named: &[String]) -> Result<Files, ContentError> {
    let failed = |path: &Path| {
        let path = path.to_owned();
        move |error| ContentError::File { path, error }
    };
    let root = disk::full_path(package).map_err(failed(package))?;
    let mut all = Files::default();
    for name in named {
        let from = package.join(name);
        let found = disk::taken(&from).map_err(failed(&from))?;
        all.hidden.extend(found.hidden);
        for file in found.files {
            let full = disk::full_path(&file).map_err(failed(&file))?;
            if !full.starts_with(&root) || disk::is_folder(&full) {
                return Err(ContentError::Link(file));
            }
            let name = disk::name_inside(package, &file).map_err(failed(&file))?;
            let content = disk::read_inside(package, &file).map_err(failed(&file))?;
            all.items.push(Item {
                path: format!("{FOLDER}/{name}"),
                kind: Kind::File(content),
            });
            all.from.push(file);
        }
    }
    // A name in the list is asked for, also if it lies in a folder that is there too.
    let named: Vec<_> = named.iter().map(|name| package.join(name)).collect();
    all.hidden.retain(|hidden| !named.contains(hidden));
    Ok(all)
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
