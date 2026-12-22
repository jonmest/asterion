//! A file that is written as a whole and then takes the place of another one (PRG-13): the mode
//! `Replace` of `Files.open`, and `Files.keep`.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, fchown};
use std::path::{Path, PathBuf};

use super::system::PERMISSIONS;
use crate::machine::random;

/// The permissions of a file that a program creates: only its user reads and writes it.
pub(super) const NEW_FILE: u32 = 0o600;

/// How many links after each other are followed, as the system does it.
const MOST_LINKS: usize = 40;

/// A new file that is not at its path yet. If it never gets there, it is removed.
pub(super) struct Replacing {
    new: PathBuf,
    /// Where it belongs, which is no link.
    path: PathBuf,
}

impl Drop for Replacing {
    fn drop(&mut self) {
        // Without a file, it was kept, or somebody else removed it.
        fs::remove_file(&self.new).ok();
    }
}

impl Replacing {
    /// Puts the file at its path, with the permissions of the one that is there. Its content is on
    /// the disk before.
    pub(super) fn keep(self, file: &File) -> io::Result<()> {
        if let Ok(old) = fs::metadata(&self.path) {
            take_over(file, &old)?;
        }
        save_content(file)?;
        fs::rename(&self.new, &self.path)
    }
}

/// Opens a new file for `path`. What is neither a file nor a folder, such as `/dev/null`, is opened
/// itself, because nothing can take its place.
pub(super) fn open(path: &str) -> io::Result<(File, Option<Replacing>)> {
    let path = match fs::metadata(path) {
        Ok(found) if found.is_dir() => return Err(io::Error::from_raw_os_error(libc::EISDIR)),
        Ok(found) if !found.is_file() => {
            let file = OpenOptions::new().write(true).open(path)?;
            return Ok((file, None));
        }
        Ok(_) => fs::canonicalize(path)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => new_path(path)?,
        Err(error) => return Err(error),
    };
    let new = beside(&path);
    let mut options = OpenOptions::new();
    let options = options.write(true).create_new(true).mode(NEW_FILE);
    let file = options.open(&new)?;
    Ok((file, Some(Replacing { new, path })))
}

/// Where a file belongs that is not there yet: at `path`, or where a link at `path` leads to.
fn new_path(path: &str) -> io::Result<PathBuf> {
    if path.is_empty() {
        return Err(io::Error::from_raw_os_error(libc::ENOENT));
    }
    if path.ends_with('/') {
        return Err(io::Error::from_raw_os_error(libc::EISDIR));
    }
    let mut path = PathBuf::from(path);
    for _ in 0..MOST_LINKS {
        let Ok(target) = fs::read_link(&path) else {
            return Ok(path);
        };
        path = path.parent().unwrap_or(Path::new("")).join(target);
    }
    Err(io::Error::from_raw_os_error(libc::ELOOP))
}

/// A path in the folder of `path` that nothing has. It starts with a dot, so that a program that
/// looks at the folder meanwhile can leave it out, and is short enough for every disk.
pub(super) fn beside(path: &Path) -> PathBuf {
    let mut bytes = [0; 8];
    random::fill(&mut bytes);
    path.with_file_name(format!(".asterion-{:016x}", u64::from_be_bytes(bytes)))
}

/// Gives a file the owner, the group, and the permissions of another one. Only some users may give
/// a file to others, so it stays with its user if that is refused.
pub(super) fn take_over(file: &File, old: &fs::Metadata) -> io::Result<()> {
    let new = file.metadata()?;
    if (new.uid(), new.gid()) != (old.uid(), old.gid()) {
        fchown(file, Some(old.uid()), Some(old.gid()))
            .or_else(|_| fchown(file, None, Some(old.gid())))
            .ok();
    }
    file.set_permissions(Permissions::from_mode(old.mode() & PERMISSIONS))
}

/// Waits until the content of a file is on the disk. A file system that cannot do this is no
/// failure.
pub(super) fn save_content(file: &File) -> io::Result<()> {
    match file.sync_data() {
        Err(error)
            if !matches!(
                error.kind(),
                io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
            ) =>
        {
            Err(error)
        }
        Ok(()) | Err(_) => Ok(()),
    }
}
