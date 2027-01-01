//! A file that is written as a whole and then takes the place of another one (PRG-13): the mode
//! `Files.replace_file` and `Files.keep_file`.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, fchown};
use std::path::{Path, PathBuf};

use super::permissions::{self, Access, NEW_FILE, PERMISSIONS, PRIVATE};
use super::problems;
use crate::machine::random;

/// How many links after each other are followed, as the system does it.
const MOST_LINKS: usize = 40;

/// A new file that is not at its path yet. If it never gets there, it is removed.
pub(super) struct Replacing {
    new: PathBuf,
    /// Where it belongs, which is no link.
    path: PathBuf,
    access: Access,
    is_kept: bool,
}

/// When a file gets its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Moment {
    /// As soon as its content is on the disk, where it survives a power failure.
    Lasting,
    /// Now, for one of many files that can all be written again.
    AtOnce,
}

impl Drop for Replacing {
    fn drop(&mut self) {
        if !self.is_kept {
            // Without a file, somebody else removed it.
            fs::remove_file(&self.new).ok();
        }
    }
}

impl Replacing {
    /// Puts the file at its path, with the owner and the permissions of the one that is there, or
    /// those of a new file. A private one stays private.
    pub(super) fn keep(mut self, file: &File, moment: Moment) -> io::Result<()> {
        let old = match fs::metadata(&self.path) {
            Ok(old) => Some(old),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        let mode = match (self.access, &old) {
            (Access::Private, _) => PRIVATE,
            (Access::Usual | Access::Like(_), Some(old)) => old.mode() & PERMISSIONS,
            (Access::Usual, None) => permissions::of_new_file(NEW_FILE),
            (Access::Like(mode), None) => permissions::of_new_file(mode & PERMISSIONS),
        };
        set_owner_and_mode(file, old.as_ref(), mode)?;
        if moment == Moment::Lasting {
            save_content(file)?;
        }
        problems::go_on()?;
        fs::rename(&self.new, &self.path)?;
        self.is_kept = true;
        Ok(())
    }
}

/// Opens a new file for `path`. What is neither a file nor a folder, such as `/dev/null`, is opened
/// itself, because nothing can take its place. Until the new file is kept, only its user can read it.
pub(super) fn open(path: &Path, access: Access) -> io::Result<(File, Option<Replacing>)> {
    let path = match fs::metadata(path) {
        Ok(found) if found.is_dir() => return Err(io::Error::from_raw_os_error(libc::EISDIR)),
        Ok(found) if !found.is_file() => {
            let mut options = OpenOptions::new();
            let options = options.write(true).custom_flags(libc::O_NONBLOCK);
            let file = options.open(path)?;
            return Ok((file, None));
        }
        Ok(_) => fs::canonicalize(path)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => new_path(path)?,
        Err(error) => return Err(error),
    };
    let new = beside(&path);
    let mut options = OpenOptions::new();
    let options = options.write(true).create_new(true).mode(PRIVATE);
    let file = options.open(&new)?;
    let replacing = Replacing {
        new,
        path,
        access,
        is_kept: false,
    };
    Ok((file, Some(replacing)))
}

/// Where a file belongs that is not there yet: at `path`, or where a link at `path` leads to.
fn new_path(path: &Path) -> io::Result<PathBuf> {
    let bytes = path.as_os_str().as_bytes();
    if bytes.is_empty() {
        return Err(io::Error::from_raw_os_error(libc::ENOENT));
    }
    if bytes.ends_with(b"/") {
        return Err(io::Error::from_raw_os_error(libc::EISDIR));
    }
    let mut path = path.to_owned();
    for _ in 0..MOST_LINKS {
        let Ok(target) = fs::read_link(&path) else {
            return Ok(path);
        };
        if target.as_os_str().as_bytes().ends_with(b"/") {
            return Err(io::Error::from_raw_os_error(libc::EISDIR));
        }
        path = path.parent().unwrap_or(Path::new("")).join(target);
    }
    Err(io::Error::from_raw_os_error(libc::ELOOP))
}

/// A path in the folder of `path` that nothing has. It starts with a dot, so that a program that
/// looks at the folder meanwhile can leave it out, and is short enough for every disk.
pub(super) fn beside(path: &Path) -> PathBuf {
    let mut bytes = [0; 8];
    random::fill_small(&mut bytes);
    path.with_file_name(format!(".asterion-{:016x}", u64::from_be_bytes(bytes)))
}

/// Gives a file the owner, the group, and the permissions of another one.
pub(super) fn take_over(file: &File, old: &fs::Metadata) -> io::Result<()> {
    set_owner_and_mode(file, Some(old), old.mode() & PERMISSIONS)
}

/// Gives a file the owner and the group of another one, and its permissions. Only some users may give a file to
/// others, so it stays with its user if that is refused. It asks the system about the file once.
fn set_owner_and_mode(file: &File, old: Option<&fs::Metadata>, permissions: u32) -> io::Result<()> {
    let new = file.metadata()?;
    if let Some(old) = old
        && (new.uid(), new.gid()) != (old.uid(), old.gid())
    {
        fchown(file, Some(old.uid()), Some(old.gid()))
            .or_else(|_| fchown(file, None, Some(old.gid())))
            .ok();
    }
    if new.mode() & PERMISSIONS != permissions {
        file.set_permissions(Permissions::from_mode(permissions))?;
    }
    Ok(())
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
