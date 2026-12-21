//! Finds out that the files of a program changed, by comparing when each was changed last and its
//! size (PKG-22). There is no watcher of the system: listing a few hundred files and reading their
//! stamps takes about a millisecond, so it is done several times a second.

use std::path::{Path, PathBuf};

use crate::disk::{self, Stamp};
use crate::packages::search;

/// Whether the files directly in the folder of a package are watched too, such as `index.html`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Directly {
    Watched,
    /// They are not, as a service can keep its data there.
    Left,
}

/// The files of a program, and what they were like when they were last looked at.
pub(crate) struct Watched {
    /// The package that is built.
    package: PathBuf,
    directly: Directly,
    /// The folders of the packages that the program is made of, which can change.
    folders: Vec<PathBuf>,
    seen: Vec<Seen>,
}

/// A file, and its stamp when it was last looked at.
#[derive(PartialEq, Eq)]
struct Seen {
    path: PathBuf,
    /// `None` if it could not be read, as while an editor replaces it.
    stamp: Option<Stamp>,
}

impl Watched {
    /// Starts to watch the package in `package` and the packages that it uses.
    pub(crate) fn new(package: &Path, directly: Directly) -> Self {
        let mut watched = Self {
            package: package.to_owned(),
            directly,
            folders: Vec::new(),
            seen: Vec::new(),
        };
        watched.find_packages();
        watched.seen = watched.look();
        watched
    }

    /// Looks for the packages of the program again, after a build, as their list can change with
    /// `asterion.toml`.
    pub(crate) fn find_packages(&mut self) {
        let Ok(packages) = search::find(&self.package) else {
            // A broken `asterion.toml` keeps the packages that were found before.
            return;
        };
        let cache = disk::cache();
        // A package from Git does not change: another commit is another folder.
        let is_fetched = |folder: &PathBuf| {
            let mut fetched = packages.fetched.iter();
            fetched.any(|package| folder.starts_with(&package.checkout))
                || cache
                    .as_ref()
                    .is_some_and(|cache| folder.starts_with(cache))
        };
        let found = packages.found.into_iter().map(|package| package.folder);
        self.folders = found.filter(|folder| !is_fetched(folder)).collect();
    }

    /// Whether a file was added, removed, or changed since the last call.
    pub(crate) fn changed(&mut self) -> bool {
        let now = self.look();
        let changed = now != self.seen;
        self.seen = now;
        changed
    }

    /// The files and their stamps now.
    fn look(&self) -> Vec<Seen> {
        let mut paths = files(&self.folders);
        if self.directly == Directly::Watched {
            paths.extend(files_directly_in(&self.package));
        }
        paths.sort();
        paths.dedup();
        let seen = paths.into_iter().map(|path| Seen {
            stamp: disk::stamp(&path).ok(),
            path,
        });
        seen.collect()
    }
}

/// The files directly in the folder of `package` that are watched.
fn files_directly_in(package: &Path) -> Vec<PathBuf> {
    let mut found = disk::files_in(package).unwrap_or_default();
    found.retain(|path| is_seen(path, package));
    found
}

/// The files to watch in every package: `asterion.toml`, and those in `src`.
fn files(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for folder in folders {
        found.push(folder.join("asterion.toml"));
        let inside = disk::all_files(&folder.join("src")).unwrap_or_default();
        let source = folder.join("src");
        found.extend(inside.into_iter().filter(|path| is_seen(path, &source)));
    }
    found
}

/// Whether the file at `path` inside `folder` is one to watch: not hidden, as the files that an
/// editor keeps for itself, and not a copy that it leaves, as `main.ast~`.
fn is_seen(path: &Path, folder: &Path) -> bool {
    let inside = path.strip_prefix(folder).unwrap_or(path);
    let mut parts = inside.iter();
    let is_hidden = parts.any(|part| part.as_encoded_bytes().starts_with(b"."));
    let is_copy = path.as_os_str().as_encoded_bytes().ends_with(b"~");
    !is_hidden && !is_copy
}
