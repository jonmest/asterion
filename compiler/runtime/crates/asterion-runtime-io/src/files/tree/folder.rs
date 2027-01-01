//! An open folder, and what is done with the names in it. What a name leads to is always looked for
//! in the folder that is open, and a link is never followed. So nobody can lead a walk or a copy out
//! of its folder by putting a link where a folder was a moment ago.

use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, RawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use crate::files::facts::Kind;

/// How a folder is opened: without waiting, and closed in the programs that this one starts.
const FOLDER: i32 = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;

/// A folder that is open.
pub(crate) struct Folder(File);

/// A name in a folder, and what it is.
pub(crate) struct Named {
    pub(crate) name: OsString,
    pub(crate) kind: Kind,
}

/// What tells a file or folder from all others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Identity {
    disk: u64,
    number: u64,
}

/// A list of the names in a folder that the system reads.
struct List(*mut libc::DIR);

impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: `fdopendir` gave the pointer, and nothing else closes it.
        unsafe { libc::closedir(self.0) };
    }
}

fn text(name: &OsStr) -> io::Result<CString> {
    Ok(CString::new(name.as_bytes())?)
}

/// The result of a call of the system that gives a negative number if it failed.
fn checked(result: i32) -> io::Result<i32> {
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(result)
}

impl Folder {
    /// Opens the folder at a path, also through a link.
    pub(crate) fn open(path: &Path) -> io::Result<Folder> {
        let mut options = OpenOptions::new();
        let options = options.read(true).custom_flags(libc::O_DIRECTORY);
        options.open(path).map(Folder)
    }

    /// Opens a folder in this one. Fails for a link.
    pub(crate) fn folder(&self, name: &OsStr) -> io::Result<Folder> {
        self.opened(name, FOLDER | libc::O_NOFOLLOW).map(Folder)
    }

    /// Opens a file in this folder for reading. Fails for a link, and does not wait for anything.
    pub(crate) fn file(&self, name: &OsStr) -> io::Result<File> {
        let flags = libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NONBLOCK;
        self.opened(name, flags | libc::O_NOFOLLOW)
    }

    /// Creates a file in this folder that only the user can open. Fails if the name is there.
    pub(crate) fn new_file(&self, name: &OsStr) -> io::Result<File> {
        let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC;
        self.opened(name, flags)
    }

    fn opened(&self, name: &OsStr, flags: i32) -> io::Result<File> {
        let name = text(name)?;
        // SAFETY: the folder is open, and `name` ends with a zero.
        let opened = unsafe { libc::openat(self.0.as_raw_fd(), name.as_ptr(), flags, 0o600) };
        let opened = checked(opened)?;
        // SAFETY: the number is that of a file that was just opened, which nothing else has.
        Ok(unsafe { File::from_raw_fd(opened) })
    }

    /// The folder itself as a file, for its permissions and dates.
    pub(crate) fn itself(&self) -> &File {
        &self.0
    }

    pub(crate) fn identity(&self) -> io::Result<Identity> {
        let found = self.0.metadata()?;
        Ok(Identity {
            disk: found.dev(),
            number: found.ino(),
        })
    }

    /// Creates a folder in this one that only the user can open.
    pub(crate) fn create(&self, name: &OsStr) -> io::Result<()> {
        let name = text(name)?;
        // SAFETY: the folder is open, and `name` ends with a zero.
        checked(unsafe { libc::mkdirat(self.0.as_raw_fd(), name.as_ptr(), 0o700) })?;
        Ok(())
    }

    /// Creates a link in this folder.
    pub(crate) fn create_link(&self, name: &OsStr, target: &OsStr) -> io::Result<()> {
        let (name, target) = (text(name)?, text(target)?);
        // SAFETY: the folder is open, and both texts end with a zero.
        let made = unsafe { libc::symlinkat(target.as_ptr(), self.0.as_raw_fd(), name.as_ptr()) };
        checked(made)?;
        Ok(())
    }

    /// Where a link in this folder leads.
    pub(crate) fn link(&self, name: &OsStr) -> io::Result<OsString> {
        let name = text(name)?;
        let mut target = vec![0_u8; 4096];
        // SAFETY: the folder is open, `name` ends with a zero, and `target` has room for so many
        // bytes.
        let length = unsafe {
            libc::readlinkat(
                self.0.as_raw_fd(),
                name.as_ptr(),
                target.as_mut_ptr().cast(),
                target.len(),
            )
        };
        let length = usize::try_from(length).map_err(|_| io::Error::last_os_error())?;
        target.truncate(length);
        Ok(OsString::from_vec(target))
    }

    /// Gives something in this folder another name in it, in one step, and replaces what has it.
    pub(crate) fn rename(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        let folder = self.0.as_raw_fd();
        let (from, to) = (text(from)?, text(to)?);
        // SAFETY: the folder is open, and both texts end with a zero.
        checked(unsafe { libc::renameat(folder, from.as_ptr(), folder, to.as_ptr()) })?;
        Ok(())
    }

    /// Removes a file or a link in this folder.
    pub(crate) fn remove(&self, name: &OsStr) -> io::Result<()> {
        let name = text(name)?;
        // SAFETY: the folder is open, and `name` ends with a zero.
        checked(unsafe { libc::unlinkat(self.0.as_raw_fd(), name.as_ptr(), 0) })?;
        Ok(())
    }

    /// What is in the folder, in no order.
    pub(crate) fn names(&self) -> io::Result<Vec<Named>> {
        let list = self.list()?;
        let mut found = Vec::new();
        loop {
            // SAFETY: `__errno_location` has no conditions.
            let number = unsafe { libc::__errno_location() };
            // SAFETY: `errno` is a value of this thread. It tells an error of `readdir` from the end.
            unsafe { *number = 0 };
            // SAFETY: the list is open, and only this function reads it.
            let entry = unsafe { libc::readdir(list.0) };
            if entry.is_null() {
                let error = io::Error::last_os_error();
                return if error.raw_os_error() == Some(0) {
                    Ok(found)
                } else {
                    Err(error)
                };
            }
            // SAFETY: `readdir` gave an entry that is valid until the next call.
            let name = unsafe { &raw const (*entry).d_name };
            // SAFETY: the name in an entry ends with a zero.
            let name = unsafe { CStr::from_ptr(name.cast()) };
            // SAFETY: as for the name.
            let kind = unsafe { (*entry).d_type };
            if name == c"." || name == c".." {
                continue;
            }
            let name = OsStr::from_bytes(name.to_bytes()).to_owned();
            if let Some(kind) = self.kind(kind, &name)? {
                found.push(Named { name, kind });
            }
        }
    }

    /// A list with a place of its own, so that the folder can be read again.
    fn list(&self) -> io::Result<List> {
        let own: RawFd = self.opened(OsStr::new("."), FOLDER)?.into_raw_fd();
        // SAFETY: the number is that of an open folder, which the list takes.
        let list = unsafe { libc::fdopendir(own) };
        if list.is_null() {
            let error = io::Error::last_os_error();
            // SAFETY: the list did not take it, so nothing else closes it.
            drop(unsafe { File::from_raw_fd(own) });
            return Err(error);
        }
        Ok(List(list))
    }

    /// What a name is. Some disks do not say it with the name. `None` if it is gone.
    fn kind(&self, code: u8, name: &OsStr) -> io::Result<Option<Kind>> {
        let kind = match code {
            libc::DT_REG => Kind::PlainFile,
            libc::DT_DIR => Kind::Folder,
            libc::DT_LNK => Kind::Link,
            libc::DT_FIFO => Kind::Pipe,
            libc::DT_SOCK => Kind::Socket,
            libc::DT_CHR | libc::DT_BLK => Kind::Device,
            _ => return self.look_at(name),
        };
        Ok(Some(kind))
    }

    fn look_at(&self, name: &OsStr) -> io::Result<Option<Kind>> {
        let name = text(name)?;
        let mut found = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: the folder is open, `name` ends with a zero, and `found` is valid for writing.
        let result = unsafe {
            libc::fstatat(
                self.0.as_raw_fd(),
                name.as_ptr(),
                found.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if result < 0 {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(None)
            } else {
                Err(error)
            };
        }
        // SAFETY: the call succeeded and wrote what it found into `found`.
        let found = unsafe { found.assume_init() };
        let kind = match found.st_mode & libc::S_IFMT {
            libc::S_IFREG => Kind::PlainFile,
            libc::S_IFDIR => Kind::Folder,
            libc::S_IFLNK => Kind::Link,
            libc::S_IFIFO => Kind::Pipe,
            libc::S_IFSOCK => Kind::Socket,
            _ => Kind::Device,
        };
        Ok(Some(kind))
    }
}

/// Whether an error says that a folder is gone, or that something else is in its place.
pub(crate) fn is_gone(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP)
    )
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::{env, process};

    use super::Folder;
    use crate::files::facts::Kind;

    // [PRG-53]
    #[test]
    fn an_unknown_kind_is_found_without_opening_the_name() {
        let folder = env::temp_dir().join(format!("asterion-folder-kind-{}", process::id()));
        fs::create_dir_all(folder.join("dir")).unwrap();
        fs::write(folder.join("file"), b"x").unwrap();
        symlink("file", folder.join("link")).unwrap();
        let open = Folder::open(&folder).unwrap();
        assert_eq!(
            open.look_at(OsStr::new("file")).unwrap(),
            Some(Kind::PlainFile)
        );
        assert_eq!(open.look_at(OsStr::new("dir")).unwrap(), Some(Kind::Folder));
        assert_eq!(open.look_at(OsStr::new("link")).unwrap(), Some(Kind::Link));
        assert_eq!(open.look_at(OsStr::new("missing")).unwrap(), None);
        fs::remove_dir_all(folder).unwrap();
    }
}
