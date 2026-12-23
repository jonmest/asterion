//! What the system says about changes in folders (`inotify` of Linux).

use std::ffi::{CString, OsStr, OsString};
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// What is asked for. `IN_MODIFY` comes while a file is written, and `IN_CLOSE_WRITE` at the end.
const WANTED: u32 = libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MODIFY
    | libc::IN_CLOSE_WRITE
    | libc::IN_ATTRIB
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_DELETE_SELF
    | libc::IN_MOVE_SELF
    | libc::IN_ONLYDIR
    | libc::IN_EXCL_UNLINK;

/// The size of an event without its name.
const HEAD: usize = 16;

/// The changes that a program waits for. Its file can be waited on.
pub(super) struct Inotify(File);

/// Something that happened.
#[derive(Debug, Clone)]
pub(super) struct Event {
    /// The number of the folder, from `add`.
    pub(super) folder: i32,
    /// The name in the folder, or nothing if it is about the folder itself.
    pub(super) name: OsString,
    what: u32,
}

impl Event {
    /// Whether the system lost events, because the program did not read them for long.
    pub(super) fn is_overflow(&self) -> bool {
        self.what & libc::IN_Q_OVERFLOW != 0
    }

    /// Whether the content of a file changed. Its date may be the same as before.
    pub(super) fn is_written(&self) -> bool {
        self.what & libc::IN_MODIFY != 0
    }
}

impl AsRawFd for Inotify {
    fn as_raw_fd(&self) -> i32 {
        self.0.as_raw_fd()
    }
}

impl Inotify {
    pub(super) fn new() -> io::Result<Inotify> {
        // SAFETY: `inotify_init1` has no conditions.
        let opened = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if opened < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the number is that of a file that was just opened, which nothing else has.
        Ok(Inotify(unsafe { File::from_raw_fd(opened) }))
    }

    /// Asks for the changes in a folder, and gives its number. The same folder has the same number
    /// again. A link is followed only if the caller says so.
    pub(super) fn add(&self, path: &Path, links: Links) -> io::Result<i32> {
        let path = CString::new(path.as_os_str().as_bytes())?;
        let wanted = match links {
            Links::Followed => WANTED,
            Links::Refused => WANTED | libc::IN_DONT_FOLLOW,
        };
        // SAFETY: the file is open, and `path` ends with a zero.
        let added = unsafe { libc::inotify_add_watch(self.0.as_raw_fd(), path.as_ptr(), wanted) };
        if added < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(added)
    }

    /// Asks no more for the changes in a folder. One that is gone already is no failure.
    pub(super) fn remove(&self, folder: i32) {
        // SAFETY: the file is open, and a number that is not in use only gives an error.
        unsafe { libc::inotify_rm_watch(self.0.as_raw_fd(), folder) };
    }

    /// The events that wait. Fails with `WouldBlock` if there are none.
    pub(super) fn read(&self) -> io::Result<Vec<Event>> {
        let mut bytes = vec![0; 65536];
        let length = (&self.0).read(&mut bytes)?;
        bytes.truncate(length);
        Ok(events(&bytes))
    }
}

/// What `Inotify::add` does with a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Links {
    Followed,
    Refused,
}

/// Reads events: the number of the folder, what happened, a number for moves, the length of the
/// name, and the name with zeros after it.
fn events(mut bytes: &[u8]) -> Vec<Event> {
    let mut found = Vec::new();
    while let Some((head, rest)) = bytes.split_at_checked(HEAD) {
        let word = |at: usize| {
            let part = head.get(at..at + 4).and_then(|part| part.try_into().ok());
            u32::from_ne_bytes(part.unwrap_or_default())
        };
        let length = usize::try_from(word(12)).unwrap_or(usize::MAX);
        let Some((name, rest)) = rest.split_at_checked(length) else {
            break;
        };
        let name = name.split(|byte| *byte == 0).next().unwrap_or_default();
        found.push(Event {
            folder: word(0).cast_signed(),
            name: OsStr::from_bytes(name).to_owned(),
            what: word(4),
        });
        bytes = rest;
    }
    found
}
