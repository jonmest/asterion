//! Reading and writing source files.

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::Write;
#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};
use std::{env, fs, io, process};

#[cfg(target_os = "linux")]
use rustix::fs::{MemfdFlags, memfd_create};
#[cfg(target_os = "linux")]
use rustix::io as fd;

pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    fs::read(path)
}

/// The path from the root of the file system, without links.
pub(crate) fn full_path(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path)
}

/// Writes a file, and creates the folders around it.
pub(crate) fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, content)
}

/// Writes a file that is needed only for a short time, into the folder of the system for such
/// files. The name of the file starts with `name`.
pub(crate) fn temporary(name: &str, content: &[u8]) -> io::Result<PathBuf> {
    let name = format!("{name}-{}.mjs", process::id());
    let path = env::temp_dir().join(name);
    fs::write(&path, content)?;
    Ok(path)
}

/// Makes one folder, whose parent exists. An error of the kind `AlreadyExists` if something is
/// there already, even if it came a moment ago.
pub(crate) fn create_new_folder(path: &Path) -> io::Result<()> {
    fs::create_dir(path)
}

/// Writes a file that is not there yet, and creates the folders around it. `false` if something
/// is there already, which is kept as it is.
pub(crate) fn write_new(path: &Path, content: &[u8]) -> io::Result<bool> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let opened = OpenOptions::new().write(true).create_new(true).open(path);
    match opened {
        Ok(mut file) => file.write_all(content).map(|()| true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether there is anything at `path`, without following a link.
pub(crate) fn exists(path: &Path) -> io::Result<bool> {
    fs::symlink_metadata(path).map(|_| true).or_else(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            Ok(false)
        } else {
            Err(error)
        }
    })
}

/// The folder that the command was started in.
pub(crate) fn current_folder() -> io::Result<PathBuf> {
    env::current_dir()
}

pub(crate) fn remove(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

/// Removes a folder that has nothing in it. An error if it has.
pub(crate) fn remove_empty_folder(path: &Path) -> io::Result<()> {
    fs::remove_dir(path)
}

/// Replaces the file in one step, so that a crash never leaves half a file behind.
pub(crate) fn replace(path: &Path, text: &str) -> io::Result<()> {
    // The file itself, and not a link to it, is replaced.
    let (path, permissions) = match fs::canonicalize(path) {
        Ok(existing) => {
            let permissions = fs::metadata(&existing)?.permissions();
            (existing, Some(permissions))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let parent = path
                .parent()
                .filter(|folder| !folder.as_os_str().is_empty());
            if let Some(folder) = parent {
                fs::create_dir_all(folder)?;
            }
            (path.to_owned(), None)
        }
        Err(error) => return Err(error),
    };
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", process::id()));
    let temporary = path.with_file_name(name);
    let written = fs::write(&temporary, text)
        .and_then(|()| match &permissions {
            Some(permissions) => fs::set_permissions(&temporary, permissions.clone()),
            None => Ok(()),
        })
        .and_then(|()| fs::rename(&temporary, &path));
    if written.is_err() {
        // The first error is the one that matters.
        fs::remove_file(&temporary).ok();
    }
    written
}

/// Whether `path` is a link, without following it. `false` if it is not there.
pub(crate) fn is_link(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.file_type().is_symlink()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// The source files at `path`, in a fixed order. Folders are searched, except hidden ones.
pub(crate) fn source_files(path: &Path) -> io::Result<Vec<PathBuf>> {
    if !fs::metadata(path)?.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let mut found = Vec::new();
    let mut folders = vec![path.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let is_hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
            let path = entry.path();
            // Links to folders are not followed, because they can form circles.
            if entry.file_type()?.is_dir() && !is_hidden {
                folders.push(path);
            } else if is_source(&path) && path.is_file() {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The folder of the user for packages that were fetched: `ASTERION_CACHE`, or `asterion` in the
/// folder of the system for files that can be made again.
pub(crate) fn cache() -> Option<PathBuf> {
    let folder = |name| env::var_os(name).filter(|value| !value.is_empty());
    if let Some(cache) = folder("ASTERION_CACHE") {
        return Some(PathBuf::from(cache));
    }
    let system = folder("XDG_CACHE_HOME").map(PathBuf::from);
    let system = system.or_else(|| Some(PathBuf::from(folder("HOME")?).join(".cache")));
    Some(system?.join("asterion"))
}

/// Whether the user asked for text without colors, with `NO_COLOR` (<https://no-color.org>).
pub(crate) fn wants_no_color() -> bool {
    env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
}

/// The arguments that the command was started with.
pub(crate) fn arguments() -> env::ArgsOs {
    env::args_os()
}

pub(crate) fn is_folder(path: &Path) -> bool {
    path.is_dir()
}

/// Whether the name of a file is that of Asterion code.
pub(crate) fn is_source(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "ast")
}

pub(crate) fn is_file(path: &Path) -> bool {
    path.is_file()
}

pub(crate) fn create_folder(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

/// Removes a folder with all that is in it. It is no error if the folder is not there.
pub(crate) fn remove_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}

/// Writes a file that nobody is meant to change, and creates the folders around it. The text is
/// written next to it first and then put in its place, so that a reader never sees half of it.
pub(crate) fn write_read_only(path: &Path, content: &[u8]) -> io::Result<()> {
    let mut written = path.as_os_str().to_owned();
    written.push(format!(".{}", process::id()));
    let written = PathBuf::from(written);
    write(&written, content)?;
    let mut permissions = fs::metadata(&written)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&written, permissions)?;
    fs::rename(&written, path)
}

pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

/// All files in `folder` and the folders in it, in a fixed order. Links are not followed.
pub(crate) fn all_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The files directly in `folder`, in a fixed order, without those in the folders in it.
pub(crate) fn files_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

/// When a file was changed last, and its size: what tells a watcher that it changed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    /// The time of the last change, from the start of 1970.
    changed: Duration,
    size: u64,
}

/// The stamp of the file at `path`.
pub(crate) fn stamp(path: &Path) -> io::Result<Stamp> {
    let metadata = fs::metadata(path)?;
    let changed = metadata.modified()?.duration_since(UNIX_EPOCH);
    Ok(Stamp {
        changed: changed.unwrap_or_default(),
        size: metadata.len(),
    })
}

/// Writes a file that the system may run, and creates the folders around it. A program that runs
/// from an earlier one goes on with it.
pub(crate) fn write_executable(path: &Path, content: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    write(path, content)?;
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)
}

/// Writes an executable that is needed only for a short time, into the folder of the system for
/// such files. The name of the file starts with `name`.
pub(crate) fn temporary_executable(name: &str, content: &[u8]) -> io::Result<PathBuf> {
    let path = env::temp_dir().join(format!("{name}-{}", process::id()));
    write_executable(&path, content)?;
    Ok(path)
}

/// An executable that is only in memory, so that nothing is left of it, whatever ends it. The file
/// goes with it. `None` where the system has no such files, or does not run them.
#[cfg(target_os = "linux")]
pub(crate) fn executable_in_memory(name: &str, content: &[u8]) -> Option<(OwnedFd, PathBuf)> {
    let flags = MemfdFlags::CLOEXEC;
    // A kernel before 6.3 does not know the flag that a later one can ask for.
    let made = memfd_create(name, flags | MemfdFlags::EXEC).or_else(|_| memfd_create(name, flags));
    let file = made.ok()?;
    let mut rest = content;
    while !rest.is_empty() {
        let written = fd::retry_on_intr(|| fd::write(&file, rest)).ok()?;
        rest = rest.get(written..).filter(|_| written > 0)?;
    }
    let path = PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()));
    Some((file, path))
}

/// The same for a system that no native program runs on.
#[cfg(not(target_os = "linux"))]
pub(crate) fn executable_in_memory(_name: &str, _content: &[u8]) -> Option<(OwnedFd, PathBuf)> {
    None
}

/// The value of a variable of the environment, if it is set.
pub(crate) fn variable(name: &str) -> Option<OsString> {
    env::var_os(name)
}

/// The running `asterion`.
pub(crate) fn self_path() -> io::Result<PathBuf> {
    env::current_exe()
}

/// A file named `name` in the folder of the running `asterion`.
pub(crate) fn next_to_self(name: &str) -> io::Result<PathBuf> {
    Ok(self_path()?
        .parent()
        .map_or_else(PathBuf::new, Path::to_owned)
        .join(name))
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::replace;

    // [PKG-08]
    #[test]
    fn a_file_is_replaced_in_one_step() {
        let folder = env::temp_dir().join(format!("asterion-replace-{}", process::id()));
        if folder.exists() {
            fs::remove_dir_all(&folder).unwrap();
        }
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("file");
        replace(&path, "one").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "one");
        replace(&path, "two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        let left: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left.len(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }
}
