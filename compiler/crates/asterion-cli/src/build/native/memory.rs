//! Files that are only in memory, so that nothing is left of them.

#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::process;

#[cfg(target_os = "linux")]
use rustix::fs::{MemfdFlags, fstat, memfd_create};
#[cfg(target_os = "linux")]
use rustix::io as fd;

/// An executable that is only in memory, so that nothing is left of it, whatever ends it. The file
/// goes with it. `None` where the system has no such files, or does not run them.
#[cfg(target_os = "linux")]
pub(super) fn executable_in_memory(name: &str, content: &[u8]) -> Option<(OwnedFd, PathBuf)> {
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
pub(super) fn executable_in_memory(_name: &str, _content: &[u8]) -> Option<(OwnedFd, PathBuf)> {
    None
}

/// A file in memory that other processes find at its path while it is open. `None` where the system
/// has no such files.
pub(crate) fn shared_in_memory(name: &str, content: &[u8]) -> Option<(OwnedFd, PathBuf)> {
    let (file, own_path) = executable_in_memory(name, content)?;
    let folder = PathBuf::from(format!("/proc/{}/fd", process::id()));
    let path = folder.join(own_path.file_name()?);
    Some((file, path))
}

/// Whether the system lets a file in memory run as a program. It can be set up not to.
#[cfg(target_os = "linux")]
pub(crate) fn can_run(file: &OwnedFd) -> bool {
    fstat(file).is_ok_and(|status| status.st_mode & 0o111 != 0)
}

/// The same for a system that no native program runs on.
#[cfg(not(target_os = "linux"))]
pub(crate) fn can_run(_file: &OwnedFd) -> bool {
    false
}
