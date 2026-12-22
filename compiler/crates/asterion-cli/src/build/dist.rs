//! The folder `dist` with what a build made, and with the file that says what went into it (PKG-19).

use std::io::{self, Write};
use std::path::Path;

use crate::build::record::{self, Build, Earlier, File};
use crate::disk;
use crate::packages::lock::{self, Entry};
use crate::packages::search::{self, PackageError};
use crate::packages::workspace;

/// What the compiler made.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Files that others read.
    Texts,
    /// Files that the system runs.
    Executables,
}

/// Writes the files of `build` and its record into the folder `to`, and removes those that only an
/// earlier build wrote there.
pub(super) fn write(to: &Path, build: &Build<'_>, kind: Kind) -> io::Result<()> {
    remove_old(to, build.foreign.iter().chain(build.made))?;
    for file in build.foreign {
        disk::write(&to.join(&file.name), &file.content)?;
    }
    for file in build.made {
        let path = to.join(&file.name);
        match kind {
            Kind::Texts => disk::write(&path, &file.content)?,
            Kind::Executables => disk::write_executable(&path, &file.content)?,
        }
    }
    disk::write(&to.join(record::FILE), build.written().as_bytes())
}

/// Removes the files that an earlier build wrote into `to` and that this one does not write, so
/// that the folder is what a first build would give (ARC-25). Other files there are left alone.
fn remove_old<'build>(to: &Path, files: impl Iterator<Item = &'build File>) -> io::Result<()> {
    let Ok(before) = disk::read(&to.join(record::FILE)) else {
        return Ok(());
    };
    let kept: Vec<_> = files.map(|file| file.name.as_str()).collect();
    for Earlier { name, sha256 } in record::files_of(&String::from_utf8_lossy(&before)) {
        // The earlier file can come from anyone. A link in its path would lead out of the folder.
        if kept.contains(&name.as_str()) || goes_through_link(to, &name) {
            continue;
        }
        // Only a file that is still what the earlier build wrote is removed.
        let is_written = disk::read(&to.join(&name)).is_ok_and(|now| lock::hash(&now) == sha256);
        if !is_written {
            continue;
        }
        match disk::remove(&to.join(&name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            Ok(()) | Err(_) => {}
        }
        // The folders that are empty now were made for it.
        let folders = Path::new(&name).ancestors().skip(1);
        let folders = folders.take_while(|folder| !folder.as_os_str().is_empty());
        for folder in folders {
            if disk::remove_empty_folder(&to.join(folder)).is_err() {
                break;
            }
        }
    }
    Ok(())
}

/// Whether a part of the path `name` inside `folder` is a link, or cannot be read.
fn goes_through_link(folder: &Path, name: &str) -> bool {
    let mut path = folder.to_owned();
    Path::new(name).iter().any(|part| {
        path.push(part);
        !matches!(disk::is_link(&path), Ok(false))
    })
}

/// What `asterion.lock` says about the packages from Git that the program at `path` uses. An
/// entry for a package that now comes from a folder, or from another commit, says nothing about
/// this build.
///
/// `None` after the problem was shown.
pub(super) fn locked(path: &Path, err: &mut impl Write) -> io::Result<Option<Vec<Entry>>> {
    match entries(path) {
        Ok(entries) => Ok(Some(entries)),
        Err(error) => {
            writeln!(err, "{error}")?;
            Ok(None)
        }
    }
}

/// The entries of [`locked`].
fn entries(path: &Path) -> Result<Vec<Entry>, PackageError> {
    let fetched = search::find(path)?.fetched;
    let folder = workspace::lock_folder(path).map_err(PackageError::Workspace)?;
    let mut entries = lock::entries(&folder).map_err(PackageError::Lock)?;
    let is_used = |entry: &Entry| {
        let mut fetched = fetched.iter();
        fetched.any(|package| package.name == entry.name && package.commit == entry.commit)
    };
    entries.retain(is_used);
    Ok(entries)
}
