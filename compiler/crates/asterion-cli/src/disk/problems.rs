//! What goes wrong with files, in words.

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::io;
use std::path::{Path, PathBuf};

/// Something in the folder of a package that leads to another place of the disk.
#[derive(Debug)]
pub(super) enum StrayError {
    /// A folder that a file should be written into is a link.
    Link(PathBuf),
    /// A file that should be taken along is somewhere else.
    Outside(PathBuf),
    /// Something that should be taken along is no file, such as a named pipe, which never ends.
    NoFile(PathBuf),
    /// The name of a file that should be taken along is not UTF-8, so it has no name elsewhere.
    Name(PathBuf),
}

impl Display for StrayError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Link(path) => write!(
                f,
                "{} is a link, and nothing is written through a link: remove it and run the \
                 command again",
                path.display()
            ),
            Self::Outside(path) => write!(
                f,
                "{} is a link that leads out of the package, and a build takes along only files \
                 of the package",
                path.display()
            ),
            Self::NoFile(path) => write!(
                f,
                "{} is no file, and a build takes along only files",
                path.display()
            ),
            Self::Name(path) => write!(
                f,
                "the name of {} is not UTF-8, so it cannot be the same in what a build writes",
                path.display()
            ),
        }
    }
}

impl Error for StrayError {}

/// The error of the system says only what went wrong, and not with which file.
pub(super) fn naming(what: &str, path: &Path, error: &io::Error) -> io::Error {
    let said = format!("cannot {what} `{}`: {error}", path.display());
    io::Error::new(error.kind(), said)
}
