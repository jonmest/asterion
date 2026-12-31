//! Reads of the system into memory that nobody has written to. Zeros that the system writes over at once cost as much
//! as copying the bytes, and most reads give fewer bytes than there is room for.

use std::io::{self, ErrorKind};
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd;

use libc::{c_int, c_void, iovec, off_t, ssize_t};

/// Adds what one read of `file` gives to `bytes`, at most `count`, and says how many bytes that are: none at the end. It
/// reads from the position `at`, or from where the system is itself.
pub(crate) fn read(
    file: &impl AsRawFd,
    bytes: &mut Vec<u8>,
    count: usize,
    at: Option<u64>,
) -> io::Result<usize> {
    let file = file.as_raw_fd();
    let at = at.map(offset).transpose()?;
    into(bytes, count, |room, count| match at {
        // SAFETY: `room` has `count` bytes that nobody else uses, and the call writes nowhere else.
        Some(at) => unsafe { libc::pread(file, room, count, at) },
        // SAFETY: as above.
        None => unsafe { libc::read(file, room, count) },
    })
}

/// The same from the position `at`, but only what the system has in memory already: it never waits for a disk.
/// `WouldBlock` says that it would have to. Any other error can also mean that the system or its file system has no
/// such read.
pub(crate) fn read_at_once(
    file: &impl AsRawFd,
    bytes: &mut Vec<u8>,
    count: usize,
    at: u64,
) -> io::Result<usize> {
    let file = file.as_raw_fd();
    let at = offset(at)?;
    into(bytes, count, |room, count| {
        let part = iovec {
            iov_base: room,
            iov_len: count,
        };
        // SAFETY: `part` is one place with `count` bytes that nobody else uses, and the call writes nowhere else.
        unsafe { libc::preadv2(file, &raw const part, ONE, at, libc::RWF_NOWAIT) }
    })
}

/// How many places a read fills.
const ONE: c_int = 1;

/// The position for the system, which refuses one that is too large with this error.
fn offset(at: u64) -> io::Result<off_t> {
    off_t::try_from(at).map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))
}

/// Lets `read` write behind `bytes`, where there is room for `count` more, and again if a signal came first.
fn into(
    bytes: &mut Vec<u8>,
    count: usize,
    read: impl Fn(*mut c_void, usize) -> ssize_t,
) -> io::Result<usize> {
    bytes.reserve(count);
    loop {
        let room: &mut [MaybeUninit<u8>] = bytes.spare_capacity_mut();
        let read = read(room.as_mut_ptr().cast(), count);
        let Ok(read) = usize::try_from(read) else {
            let error = io::Error::last_os_error();
            if error.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        };
        let length = bytes.len() + read.min(count);
        // SAFETY: the vector has room for `count` more bytes, and the system has written the first `read` of them.
        unsafe { bytes.set_len(length) };
        return Ok(read);
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::{ErrorKind, Write, pipe};
    use std::{env, process};

    use super::{read, read_at_once};

    // [PRG-13]
    #[test]
    fn a_read_adds_what_the_system_gives() {
        let path = env::temp_dir().join(format!("asterion-filling-{}", process::id()));
        fs::write(&path, "abcdef").unwrap();
        let file = File::open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let mut bytes = b"1".to_vec();
        assert_eq!(read(&file, &mut bytes, 2, Some(3)).unwrap(), 2);
        assert_eq!(read(&file, &mut bytes, 100, None).unwrap(), 6);
        assert_eq!(read(&file, &mut bytes, 100, Some(6)).unwrap(), 0);
        assert_eq!(bytes, b"1deabcdef");
        assert!(read(&file, &mut bytes, 1, Some(u64::MAX)).is_err());

        // A file system can have no such read.
        match read_at_once(&file, &mut bytes, 100, 4) {
            Ok(count) => assert_eq!((count, bytes.as_slice()), (2, &b"1deabcdefef"[..])),
            Err(error) => assert_ne!(error.kind(), ErrorKind::Interrupted),
        }
    }

    // [PRG-13]
    #[test]
    fn a_pipe_gives_what_is_in_it() {
        let (reader, mut writer) = pipe().unwrap();
        writer.write_all(b"ab").unwrap();
        let mut bytes = Vec::new();
        assert_eq!(read(&reader, &mut bytes, 100, None).unwrap(), 2);
        drop(writer);
        assert_eq!(read(&reader, &mut bytes, 100, None).unwrap(), 0);
        assert_eq!(bytes, b"ab");
    }
}
