//! Reads of the system into memory that nobody has written to. Zeros that the system writes over at once cost as much
//! as copying the bytes, and most reads give fewer bytes than there is room for.

use std::future::poll_fn;
use std::io::{self, ErrorKind};
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use asterion_runtime_values::bytes as values_bytes;
use libc::{c_int, c_void, iovec, off_t, ssize_t};
use tokio::io::{AsyncRead, ReadBuf};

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

/// How much memory the next read of a connection or a pipe gets. Most give little at a time, and one that filled its
/// memory has more to give.
#[derive(Debug)]
pub struct Room(usize);

impl Room {
    const LEAST: usize = 4096;
    const MOST: usize = 65536;

    /// That of a connection from which nothing was read yet.
    #[must_use]
    pub fn new() -> Room {
        Room(Room::LEAST)
    }

    /// Learns from a read that gave `read` bytes and had memory for `count`.
    fn learn(&mut self, read: usize, count: usize) {
        if read >= self.0 {
            self.0 = (self.0 * 4).min(Room::MOST);
        } else if read < count / 8 {
            self.0 = (count / 4).max(Room::LEAST);
        }
    }
}

impl Default for Room {
    fn default() -> Room {
        Room::new()
    }
}

/// The next bytes that come from `reader`, at most `most`, and none at its end. The memory for them is only made when
/// they are there: a connection that waits has none, and one that gets little keeps little.
///
/// # Errors
/// That of `reader`.
pub async fn next<R: AsyncRead + Unpin + ?Sized>(
    reader: &mut R,
    room: &mut Room,
    most: usize,
) -> io::Result<Vec<u8>> {
    poll_fn(|context| {
        let count = room.0.min(most);
        let bytes = if count > Room::LEAST {
            ready!(poll_large(reader, count, context))?
        } else {
            ready!(poll_small(reader, count, context))?
        };
        room.learn(bytes.len(), count);
        Poll::Ready(Ok(bytes))
    })
    .await
}

/// The next bytes that come from `reader`, at most `most`, as an `Array[u8]` of the program, and
/// none at its end. A small read goes straight from the stack into the array, without a vector.
///
/// # Errors
/// That of `reader`.
pub async fn next_array<R: AsyncRead + Unpin + ?Sized>(
    reader: &mut R,
    room: &mut Room,
    most: usize,
) -> io::Result<u64> {
    poll_fn(|context| {
        let count = room.0.min(most);
        let (bytes, read) = if count > Room::LEAST {
            let bytes = ready!(poll_large(reader, count, context))?;
            let read = bytes.len();
            (values_bytes::array(&bytes), read)
        } else {
            let mut place = [MaybeUninit::uninit(); Room::LEAST];
            let mut into = ReadBuf::uninit(place.get_mut(..count).unwrap_or_default());
            ready!(Pin::new(&mut *reader).poll_read(context, &mut into))?;
            let read = into.filled().len();
            (values_bytes::array(into.filled()), read)
        };
        room.learn(read, count);
        Poll::Ready(Ok(bytes))
    })
    .await
}

/// Reads at most `count` bytes onto the stack first, and makes memory for as many as came. Most reads of a connection
/// give little, and the first look mostly finds nothing.
fn poll_small<R: AsyncRead + Unpin + ?Sized>(
    reader: &mut R,
    count: usize,
    context: &mut Context<'_>,
) -> Poll<io::Result<Vec<u8>>> {
    let mut place = [MaybeUninit::uninit(); Room::LEAST];
    let mut into = ReadBuf::uninit(place.get_mut(..count).unwrap_or_default());
    ready!(Pin::new(&mut *reader).poll_read(context, &mut into))?;
    Poll::Ready(Ok(into.filled().to_vec()))
}

/// Reads at most `count` bytes to where they stay. The read before filled its memory, so this one likely does too.
fn poll_large<R: AsyncRead + Unpin + ?Sized>(
    reader: &mut R,
    count: usize,
    context: &mut Context<'_>,
) -> Poll<io::Result<Vec<u8>>> {
    let mut bytes = Vec::with_capacity(count);
    let free = bytes.spare_capacity_mut().get_mut(..count);
    let mut into = ReadBuf::uninit(free.unwrap_or_default());
    ready!(Pin::new(&mut *reader).poll_read(context, &mut into))?;
    let read = into.filled().len();
    // SAFETY: the vector has room for `count` bytes, and `into` says that the first `read` of them were written.
    unsafe { bytes.set_len(read) };
    Poll::Ready(Ok(bytes))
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
    let room: &mut [MaybeUninit<u8>] = bytes.spare_capacity_mut();
    let read = once(read, room.as_mut_ptr().cast(), count)?;
    let length = bytes.len() + read.min(count);
    // SAFETY: the vector has room for `count` more bytes, and the system has written the first `read` of them.
    unsafe { bytes.set_len(length) };
    Ok(read)
}

/// Calls `read` once at `place`, again if a signal came first, and says how many bytes came.
fn once(
    read: impl Fn(*mut c_void, usize) -> ssize_t,
    place: *mut c_void,
    count: usize,
) -> io::Result<usize> {
    loop {
        let result = read(place, count);
        let Ok(read) = usize::try_from(result) else {
            let error = io::Error::last_os_error();
            if error.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        };
        return Ok(read.min(count));
    }
}

/// The same as [`read_at_once`] into a slice whose bytes are not written yet.
pub(crate) fn read_at_once_into(
    file: &impl AsRawFd,
    room: &mut [MaybeUninit<u8>],
    at: u64,
) -> io::Result<usize> {
    let file = file.as_raw_fd();
    let at = offset(at)?;
    let count = room.len();
    once(
        |place, count| {
            let part = iovec {
                iov_base: place,
                iov_len: count,
            };
            // SAFETY: `part` is one place with `count` bytes that nobody else uses, and the call writes nowhere else.
            unsafe { libc::preadv2(file, &raw const part, ONE, at, libc::RWF_NOWAIT) }
        },
        room.as_mut_ptr().cast(),
        count,
    )
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::{ErrorKind, Write, pipe};
    use std::{env, process};

    use super::{Room, next, next_array, read, read_at_once};
    use crate::reactor;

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

    // [PRG-17]
    #[test]
    fn a_reader_with_much_to_give_gets_more_memory_and_one_with_little_less() {
        let (mut all, mut room) = (vec![7; 100_000], Room::new());
        all.push(8);
        let mut from = all.as_slice();
        let mut lengths = Vec::new();
        reactor::block_on(async {
            loop {
                let part = next(&mut from, &mut room, usize::MAX).await.unwrap();
                assert!(part.capacity() <= 65536);
                if part.is_empty() {
                    break;
                }
                lengths.push(part.len());
            }
            assert_eq!(lengths, [4096, 16384, 65536, 13985]);
        });
        // The end gave nothing.
        for expected in [16384, 4096, 4096] {
            assert_eq!(room.0, expected);
            room.learn(20, room.0);
        }
    }

    // [PRG-17]
    #[test]
    fn a_reader_gives_no_more_than_somebody_wants() {
        for (has, most, length) in [(9, 5, 5), (4, 100, 4), (1, 0, 0)] {
            let all = vec![7; has];
            let (mut from, mut room) = (all.as_slice(), Room::new());
            let part = reactor::block_on(next(&mut from, &mut room, most)).unwrap();
            assert_eq!((part.len(), part.capacity()), (length, length));
            assert_eq!(room.0, Room::LEAST);
        }
    }

    // [PRG-17]
    #[test]
    fn a_read_goes_into_its_array_from_the_stack_or_a_buffer() {
        use asterion_runtime_objects::objects;
        use asterion_runtime_values::bytes::to_vec;

        let mut small = &b"abc"[..];
        let mut room = Room::new();
        let array = reactor::block_on(next_array(&mut small, &mut room, 10)).unwrap();
        assert_eq!(to_vec(array), b"abc");
        objects::release(array);
        let all = vec![7_u8; 5000];
        let mut large = all.as_slice();
        let mut room = Room::new();
        let mut read = 0;
        loop {
            let array = reactor::block_on(next_array(&mut large, &mut room, 100_000)).unwrap();
            let length = to_vec(array).len();
            objects::release(array);
            if length == 0 {
                break;
            }
            read += length;
        }
        assert_eq!(read, 5000);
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
