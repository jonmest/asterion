//! Reading and writing source files.

use std::error::Error;
use std::ffi::OsString;
use std::fmt::{self, Display, Formatter};
use std::fs::{DirEntry, OpenOptions, Permissions};
use std::io::Write;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, UNIX_EPOCH};
use std::{env, fs, io, process};

use rustix::fs::{FlockOperation, flock};
use rustix::io::Errno;

pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    fs::read(path)
}

/// Reads a file of the package in `folder` that becomes a part of what a build writes. An error if
/// a link leads out of that folder, to a file of the user that is not for others (PKG-10).
pub(crate) fn read_inside(folder: &Path, file: &Path) -> io::Result<Vec<u8>> {
    let full = fs::canonicalize(file)?;
    if !full.starts_with(fs::canonicalize(folder)?) {
        return Err(io::Error::other(StrayError::Outside(file.to_owned())));
    }
    if !full.is_file() {
        return Err(io::Error::other(StrayError::NoFile(file.to_owned())));
    }
    fs::read(full)
}

/// The path of `file` from the folder `folder` that it is in, with `/` between the parts.
pub(crate) fn name_inside(folder: &Path, file: &Path) -> io::Result<String> {
    let inside = file.strip_prefix(folder).unwrap_or(file);
    let parts: Option<Vec<_>> = inside.iter().map(|part| part.to_str()).collect();
    let name = parts.map(|parts| parts.join("/"));
    name.ok_or_else(|| io::Error::other(StrayError::Name(file.to_owned())))
}

/// The path from the root of the file system, without links.
pub(crate) fn full_path(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path)
}

/// Something in the folder of a package that leads to another place of the disk.
#[derive(Debug)]
enum StrayError {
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

/// What a new file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Reading,
    /// The system may run it.
    Running,
}

/// The path of `name` in `folder`, whose content can come from a stranger, as in a repository that
/// was cloned (PKG-10). Creates the folders around it. An error if one of them, or `folder`, is a
/// link, which could lead to any place of the disk. `name` has no `..` in it.
pub(crate) fn inside(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let mut path = folder.to_owned();
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent)?;
    }
    for part in Path::new(name) {
        if is_link(&path)? {
            return Err(io::Error::other(StrayError::Link(path)));
        }
        match fs::create_dir(&path) {
            Err(error) if !path.as_os_str().is_empty() && !path.is_dir() => {
                return Err(naming("make the folder", &path, &error));
            }
            Ok(()) | Err(_) => {}
        }
        path.push(part);
    }
    Ok(path)
}

/// Writes the file `name` in `folder` as [`inside`] says. The file is put in its place in one step.
/// A link with its name is replaced by the file, and a program that runs from an earlier file goes
/// on with that one.
pub(crate) fn write_inside(folder: &Path, name: &str, content: &[u8], used: Use) -> io::Result<()> {
    let permissions = match used {
        Use::Reading => None,
        Use::Running => Some(Permissions::from_mode(0o755)),
    };
    let path = inside(folder, name)?;
    put(&path, content, permissions).map_err(|error| naming("write", &path, &error))
}

/// The error of the system says only what went wrong, and not with which file.
fn naming(what: &str, path: &Path, error: &io::Error) -> io::Error {
    let said = format!("cannot {what} `{}`: {error}", path.display());
    io::Error::new(error.kind(), said)
}

/// Writes a file next to `path`, and then puts it there in one step, so that a crash never leaves
/// half a file behind. A link at `path` is replaced, not followed.
fn put(path: &Path, content: &[u8], permissions: Option<Permissions>) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", process::id()));
    let temporary = path.with_file_name(name);
    let written = write_alone(&temporary, content)
        .and_then(|()| match permissions {
            Some(permissions) => fs::set_permissions(&temporary, permissions),
            None => Ok(()),
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        // The first error is the one that matters.
        fs::remove_file(&temporary).ok();
    }
    written
}

/// Writes a file that nobody else has open: it replaces what is there, and follows no link.
fn write_alone(path: &Path, content: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(content)
}

/// Writes a file in a folder of `asterion` itself, and creates the folders around it. For a folder
/// of a package, there is [`write_inside`].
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
    let path = temporary_path(&name);
    write_alone(&path, content)?;
    Ok(path)
}

/// The path of something called `name` in the folder of the system for files that are needed only
/// for a short time.
pub(crate) fn temporary_path(name: &str) -> PathBuf {
    env::temp_dir().join(name)
}

/// Makes one folder, whose parent exists. An error of the kind `AlreadyExists` if something is
/// there already, even if it came a moment ago.
pub(crate) fn create_new_folder(path: &Path) -> io::Result<()> {
    fs::create_dir(path).map_err(|error| naming("make the folder", path, &error))
}

/// Writes the file `name` in `folder`, if it is not there yet, as [`inside`] says. `false` if
/// something is there already, which is kept as it is.
pub(crate) fn write_new(folder: &Path, name: &str, content: &[u8]) -> io::Result<bool> {
    let path = inside(folder, name)?;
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

/// Writes a file of a package in one step. If there is one already, the new one has the same
/// permissions. A link is replaced, not followed (PKG-10).
pub(crate) fn replace(path: &Path, text: &str) -> io::Result<()> {
    let permissions = match fs::symlink_metadata(path) {
        Ok(before) if before.is_file() => Some(before.permissions()),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(_) | Err(_) => None,
    };
    put(path, text.as_bytes(), permissions)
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

/// The files in a folder that a build takes along.
#[derive(Debug, Default)]
pub(crate) struct Taken {
    /// Those in the folder and the folders in it, in a fixed order.
    pub(crate) files: Vec<PathBuf>,
    /// The files and folders that were left out because their names start with `.`, as those of
    /// `.env` and `.git` do. Such files are for the person who works there, and often secret.
    pub(crate) hidden: Vec<PathBuf>,
}

/// The files that a build takes along for `path`: itself, or those of the folder that it is. Links
/// are not followed.
pub(crate) fn taken(path: &Path) -> io::Result<Taken> {
    let mut taken = Taken::default();
    if !path.is_dir() {
        taken.files.push(path.to_owned());
        return Ok(taken);
    }
    let mut folders = vec![path.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                taken.hidden.push(entry.path());
            } else if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            } else {
                taken.files.push(entry.path());
            }
        }
    }
    taken.files.sort();
    taken.hidden.sort();
    Ok(taken)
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

impl Stamp {
    /// Whether the last change was at least `time` ago.
    pub(crate) fn is_older_than(self, time: Duration) -> bool {
        let now = UNIX_EPOCH.elapsed();
        now.is_ok_and(|now| self.changed + time <= now)
    }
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

/// What is directly in `folder`, also links.
pub(crate) fn entries(folder: &Path) -> io::Result<Vec<DirEntry>> {
    fs::read_dir(folder)?.collect()
}

/// Locks the file at `path`, which is made if it is not there, until the result is dropped or the
/// program ends. `None` if another program has a lock that does not allow it. A link is an error.
pub(crate) fn lock(path: &Path, operation: FlockOperation) -> io::Result<Option<OwnedFd>> {
    if is_link(path)? {
        return Err(io::Error::other(StrayError::Link(path.to_owned())));
    }
    let file = OpenOptions::new().append(true).create(true).open(path)?;
    let file = OwnedFd::from(file);
    match flock(&file, operation) {
        Ok(()) => Ok(Some(file)),
        Err(Errno::WOULDBLOCK) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Writes an executable that is needed only for a short time, into the folder of the system for
/// such files. The name of the file starts with `name`.
pub(crate) fn temporary_executable(name: &str, content: &[u8]) -> io::Result<PathBuf> {
    let path = temporary_path(&format!("{name}-{}", process::id()));
    write_executable(&path, content)?;
    Ok(path)
}

/// Writes an executable where nothing is yet.
pub(crate) fn write_executable(path: &Path, content: &[u8]) -> io::Result<()> {
    write_alone(path, content)?;
    fs::set_permissions(path, Permissions::from_mode(0o755))
}

/// The terminal that this `asterion` was started in, to read the keyboard.
pub(crate) fn terminal() -> io::Result<Stdio> {
    let terminal = OpenOptions::new().read(true).open("/dev/tty")?;
    Ok(Stdio::from(terminal))
}

/// The value of a variable of the environment, if it is set.
pub(crate) fn variable(name: &str) -> Option<OsString> {
    env::var_os(name)
}

/// The running `asterion`, for this process to start again. Its name does not do: when somebody installs
/// another version, that is another file, and the one that runs has no name any more.
pub(crate) fn self_path() -> io::Result<PathBuf> {
    if cfg!(target_os = "linux") {
        return Ok(PathBuf::from("/proc/self/exe"));
    }
    env::current_exe()
}

/// A file named `name` in the folder of the running `asterion`.
pub(crate) fn next_to_self(name: &str) -> io::Result<PathBuf> {
    Ok(env::current_exe()?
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
