//! Reading of files that are open.
//!
//! The thread of a task takes what is there already itself: bytes that were read before, and those that the system
//! has in memory. Only a read that has to wait for a disk goes to another thread, which takes many times as long as
//! most of these reads.

use std::fs::File;
use std::io::ErrorKind;
use std::mem::{self, MaybeUninit};
use std::str;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{bytes, text};

use super::file::{AtOnce, OpenFile, at_once, wait_for, with_file};
use crate::files::problems::{self, Failed, FileProblem};
use crate::machine::filling;
use crate::reactor::{self, Turn, Work};
use crate::results;

/// The most that one read of the system takes.
const PART: usize = 1 << 20;

/// What `read_line` reads of the system at a time, and what a file keeps of its memory for the next read.
const LINE_PART: usize = 65536;

/// The least memory a read directly into an array asks for, so that a file that grew is not read in
/// tiny parts.
const SMALLEST_ARRAY_READ: usize = 4096;

/// Whether a read may wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Patience {
    /// It waits for a disk, or for a program that writes into a pipe.
    Waits,
    /// It takes only what the system has in memory.
    AtOnce,
}

/// What a read added to the bytes that wait for the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filled {
    Some,
    /// Nothing, because the file has ended.
    End,
    /// Nothing, because the read would have to wait.
    WouldWait,
}

impl OpenFile {
    fn check_read(&self) -> Result<(), Failed> {
        if self.mode.can_read() {
            Ok(())
        } else {
            Err(self.wrong_mode("read"))
        }
    }

    /// How much room a read of `count` bytes at `position` is worth, so that a small file does not take the memory of
    /// a large part: one byte more than the file had there when it was opened. The system is not asked again: a file
    /// that has grown gives its new part in several reads.
    fn room(&self, count: usize, position: u64) -> usize {
        let left = usize::try_from(self.size.saturating_sub(position)).unwrap_or(PART);
        count.min(PART).min(left.saturating_add(1).max(LINE_PART))
    }

    /// The same for a read directly into an array, whose bytes each take eight bytes of memory.
    fn array_room(&self, count: usize, position: u64) -> usize {
        let left = usize::try_from(self.size.saturating_sub(position)).unwrap_or(PART);
        count
            .min(PART)
            .min(left.saturating_add(1).max(SMALLEST_ARRAY_READ))
    }

    /// Reads at most `count` bytes at `position` directly into a new array, or gives `None` if the
    /// system would have to wait, or has no read of that kind. It does not move the place of a read.
    fn read_now_array(&mut self, count: usize, position: u64) -> Option<u64> {
        if self.at_once == AtOnce::Never || !reactor::has_turn() {
            return None;
        }
        if count == 0 {
            return Some(bytes::array(&[]));
        }
        let room = self.array_room(count, position);
        let file = &self.file;
        let filled = bytes::read_with(room, |place| read_at_once_room(file, place, position));
        match filled {
            Ok(Some(array)) => Some(array),
            Ok(None) => None,
            Err(error) => {
                if error.kind() != ErrorKind::WouldBlock {
                    self.at_once = AtOnce::Never;
                }
                None
            }
        }
    }

    /// Reads up to `count` bytes at `position` into `bytes` on this thread. `false` says that it would have to wait, and
    /// that nothing was read.
    #[cfg(test)]
    fn read_now(&mut self, bytes: &mut Vec<u8>, count: usize, position: u64) -> bool {
        // A task that finds everything in memory still lets the others have their turn.
        if self.at_once == AtOnce::Never || !reactor::has_turn() {
            return false;
        }
        let before = bytes.len();
        let is_whole = self.read_whole(bytes, self.room(count, position), position);
        if !is_whole {
            bytes.truncate(before);
        }
        is_whole
    }

    /// The same without a look at the others. The system gives fewer bytes than there are if the rest of them is not in
    /// memory. A program would take that for the end of the file, so then all of them come from a read that may wait.
    #[cfg(test)]
    fn read_whole(&mut self, bytes: &mut Vec<u8>, room: usize, position: u64) -> bool {
        let mut read = 0;
        while read < room {
            let at = position.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
            match filling::read_at_once(&self.file, bytes, room - read, at) {
                // The end of the file, if something came before. Without that, only the usual read says for sure.
                Ok(0) => return read > 0,
                Ok(more) => read += more,
                Err(error) => {
                    if error.kind() != ErrorKind::WouldBlock {
                        self.at_once = AtOnce::Never;
                    }
                    return false;
                }
            }
        }
        true
    }

    /// The bytes that wait for the program.
    fn left(&self) -> &[u8] {
        let left = self.waiting.read.get(self.waiting.used..);
        left.unwrap_or_default()
    }

    /// Notes that the program got the first `count` of the bytes that wait.
    fn is_given(&mut self, count: usize) {
        self.waiting.used += count;
        if self.waiting.used >= self.waiting.read.len() {
            self.waiting.used = 0;
            self.waiting.read.clear();
            // A part of a large file has the room for the next one already. Only a line that grew much larger
            // than a part gives some back.
            if self.waiting.read.capacity() > PART {
                self.waiting.read.shrink_to(LINE_PART);
            }
        }
    }

    /// Reads up to `count` bytes of the system behind those that wait for the program.
    fn read_more(&mut self, count: usize, patience: Patience) -> Result<Filled, Failed> {
        self.check_read()?;
        let mut bytes = mem::take(&mut self.waiting.read);
        if self.waiting.used >= bytes.len() {
            bytes.clear();
        } else if self.waiting.used > 0 {
            bytes.drain(..self.waiting.used);
        }
        self.waiting.used = 0;
        let before = bytes.len();
        let read = match (patience, self.position) {
            (Patience::AtOnce, Some(position)) if self.read_now(&mut bytes, count, position) => {
                Ok(Filled::Some)
            }
            (Patience::AtOnce, _) => Ok(Filled::WouldWait),
            (Patience::Waits, position) => {
                let room = position.map_or(count.min(PART), |at| self.room(count, at));
                let read = filling::read(&self.file, &mut bytes, room, position);
                read.map(|read| if read == 0 { Filled::End } else { Filled::Some })
            }
        };
        let read_bytes = bytes.len() - before;
        self.waiting.read = bytes;
        if let Some(position) = self.position.as_mut() {
            *position += u64::try_from(read_bytes).unwrap_or(0);
        }
        read.map_err(|error| self.failed("read", &error))
    }

    /// Reads up to `count` bytes for the program, unless some wait for it.
    fn fill(&mut self, count: usize, patience: Patience) -> Result<Filled, Failed> {
        if self.left().is_empty() {
            self.read_more(count, patience)
        } else {
            Ok(Filled::Some)
        }
    }

    /// Reads until a whole line waits for the program, unless the file ends before that.
    fn fill_line(&mut self, patience: Patience) -> Result<Filled, Failed> {
        let mut looked = 0;
        loop {
            let new = self.left().get(looked..).unwrap_or_default();
            if new.contains(&b'\n') {
                return Ok(Filled::Some);
            }
            looked = self.left().len();
            let filled = self.read_more(LINE_PART, patience)?;
            if filled != Filled::Some {
                return Ok(filled);
            }
        }
    }

    /// Gives the program up to `count` of the bytes that wait, as an `Array[u8]`, if there are some.
    fn give(&mut self, count: usize) -> Option<u64> {
        let left = self.left();
        let given = left.get(..count).unwrap_or(left);
        if given.is_empty() && count > 0 {
            return None;
        }
        let (length, given) = (given.len(), bytes::array(given));
        self.is_given(length);
        Some(given)
    }

    /// Gives the program the next line of the bytes that wait, as an `Option[String]`, if the whole line does. After
    /// the end of the file, the last line may have no end.
    fn give_line(&mut self, filled: Filled) -> Option<Result<u64, Failed>> {
        let left = self.left();
        let end = left.iter().position(|byte| *byte == b'\n');
        let (line, length) = match end {
            Some(end) => {
                let line = left.get(..end).unwrap_or_default();
                (line.strip_suffix(b"\r").unwrap_or(line), end + 1)
            }
            None if filled != Filled::End => return None,
            None if left.is_empty() => return Some(Ok(text::none())),
            None => (left, left.len()),
        };
        let line = str::from_utf8(line).map(|line| text::some_object(text::new(line)));
        self.is_given(length);
        Some(line.map_err(|_| Failed::new("read a line of", &self.path, FileProblem::NotText)))
    }
}

fn made(value: u64) -> Pair {
    Pair { value, status: 0 }
}

/// Reads at most `room.len()` bytes at `position` into `room`, without waiting. Returns how many
/// came before the end, or an error of the system.
fn read_at_once_room(
    file: &File,
    room: &mut [MaybeUninit<u8>],
    position: u64,
) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < room.len() {
        let rest = room.get_mut(filled..).unwrap_or_default();
        let at = position.saturating_add(u64::try_from(filled).unwrap_or(u64::MAX));
        match filling::read_at_once_into(file, rest, at) {
            Ok(0) => return Ok(filled),
            Ok(more) => filled += more,
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

/// `Files.read_part(file, count)`. The task takes the bytes itself, so what came after it was cancelled waits for the
/// next one: a pipe gives each byte once.
#[must_use]
pub fn read(file: u64, count: u64) -> Pair {
    if let Some(stop) = reactor::stops() {
        return stop;
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    loop {
        let given = at_once(file, |file| {
            file.check_read().ok()?;
            if !file.left().is_empty() {
                file.fill(count, Patience::AtOnce).ok()?;
                return file.give(count);
            }
            let position = file.position?;
            let array = file.read_now_array(count, position)?;
            let length = u64::try_from(bytes::len(array)).unwrap_or(0);
            file.position = Some(position.saturating_add(length));
            Some(array)
        });
        if let Some(bytes) = given {
            return made(results::ok_object(bytes));
        }
        match reactor::turn(Work::File) {
            Turn::Here => {}
            Turn::Back => continue,
            Turn::Stopped(stop) => return stop,
        }
        match wait_for(file, move |file| file.fill(count, Patience::Waits)) {
            Ok(Filled::End) => return made(results::ok_object(bytes::array(&[]))),
            Ok(Filled::Some | Filled::WouldWait) => {}
            Err(answer) => return answer,
        }
    }
}

/// `Files.next_line(file)`: the next line without its line end, or `None` at the end. The task takes it itself, as in
/// [`read`].
#[must_use]
pub fn read_line(file: u64) -> Pair {
    if let Some(stop) = reactor::stops() {
        return stop;
    }
    let mut filled = Filled::Some;
    loop {
        let line = at_once(file, |file| {
            file.give_line(filled).or_else(|| {
                file.fill_line(Patience::AtOnce).ok()?;
                file.give_line(filled)
            })
        });
        if let Some(line) = line {
            return made(problems::answer(line, results::ok_object));
        }
        match reactor::turn(Work::File) {
            Turn::Here => {}
            Turn::Back => continue,
            Turn::Stopped(stop) => return stop,
        }
        match wait_for(file, |file| file.fill_line(Patience::Waits)) {
            Ok(ended) => filled = ended,
            Err(answer) => return answer,
        }
    }
}

/// `Files.read_part_at(file, position, count)`.
#[must_use]
pub fn read_at(file: u64, position: u64, count: u64) -> Pair {
    if let Some(stop) = reactor::stops() {
        return stop;
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    loop {
        let is_read = at_once(file, |file| {
            file.check_read().ok()?;
            file.read_now_array(count, position)
        });
        if let Some(bytes) = is_read {
            return made(results::ok_object(bytes));
        }
        match reactor::turn(Work::File) {
            Turn::Here => break,
            Turn::Back => {}
            Turn::Stopped(stop) => return stop,
        }
    }
    let work = move |file: &mut OpenFile| {
        file.check_read()?;
        let mut bytes = Vec::new();
        let read = filling::read(
            &file.file,
            &mut bytes,
            file.room(count, position),
            Some(position),
        );
        read.map_err(|error| file.failed("read", &error))?;
        Ok(bytes)
    };
    with_file(file, work, |bytes| results::ok_object(bytes::array(&bytes)))
}

#[cfg(test)]
mod tests {
    use std::os::fd::AsRawFd;
    use std::{env, fs, process};

    use asterion_runtime_objects::objects;
    use asterion_runtime_values::bytes;

    use super::super::file::Mode;
    use super::super::opening::open_file;
    use super::{AtOnce, Filled, LINE_PART, OpenFile, PART, Patience};
    use crate::files::permissions::Access;

    fn opened(path: &str) -> OpenFile {
        let opened = open_file(path.to_owned(), Mode::Read, Access::Usual);
        opened.unwrap_or_else(|failed| panic!("{:?}", failed.problem))
    }

    // The files of `/proc` are made up while they are read, so nothing of them is in memory.
    // [PRG-13]
    #[test]
    fn a_file_system_without_reads_at_once_is_asked_once() {
        let mut file = opened("/proc/self/status");
        let mut bytes = Vec::new();
        assert!(!file.read_now(&mut bytes, 100, 0));
        assert_eq!((file.at_once, bytes.len()), (AtOnce::Never, 0));
        assert!(matches!(
            file.fill(100, Patience::AtOnce),
            Ok(Filled::WouldWait)
        ));
        assert!(matches!(file.fill(100, Patience::Waits), Ok(Filled::Some)));
        assert_eq!(file.left().len(), 100);
    }

    // The system can take any part of a file out of memory. That happens when memory is short, so rarely in tests.
    // [PRG-13]
    #[test]
    fn a_part_of_which_only_the_beginning_is_in_memory_comes_whole() {
        let path = env::temp_dir().join(format!("asterion-beginning-{}", process::id()));
        fs::write(&path, vec![b'a'; 100_000]).unwrap();
        let mut file = opened(path.to_str().unwrap());
        // Only what is on the disk can leave the memory.
        file.file.sync_all().unwrap();
        for start in [8192, 65536, 98304] {
            let own = file.file.as_raw_fd();
            // SAFETY: the file is open, and this only asks the system to forget what it can read again.
            unsafe { libc::posix_fadvise(own, start, 0, libc::POSIX_FADV_DONTNEED) };
            let mut bytes = Vec::new();
            let is_whole = file.read_now(&mut bytes, PART, 0);
            assert_eq!(bytes.len(), if is_whole { 100_000 } else { 0 }, "{start}");
            file.position = Some(0);
            assert!(matches!(file.fill(PART, Patience::Waits), Ok(Filled::Some)));
            assert_eq!(file.left().len(), 100_000);
            file.is_given(100_000);
        }
        fs::remove_file(path).unwrap();
    }

    // [PRG-13]
    #[test]
    fn a_file_is_read_to_its_end_also_after_it_has_grown() {
        let path = env::temp_dir().join(format!("asterion-reading-{}", process::id()));
        fs::write(&path, "ab\ncd").unwrap();
        let mut file = opened(path.to_str().unwrap());
        assert_eq!(file.room(PART, 0), LINE_PART);
        assert!(matches!(file.fill_line(Patience::Waits), Ok(Filled::Some)));
        assert_eq!((file.left(), file.place()), (&b"ab\ncd"[..], Some(0)));
        file.is_given(3);
        fs::write(&path, "ab\ncdef").unwrap();
        assert!(matches!(file.fill_line(Patience::Waits), Ok(Filled::End)));
        assert_eq!((file.left(), file.place()), (&b"cdef"[..], Some(3)));
        // At the end, only the usual read says so.
        assert!(matches!(
            file.fill_line(Patience::AtOnce),
            Ok(Filled::WouldWait)
        ));
        fs::remove_file(path).unwrap();
    }

    // [PRG-13]
    #[test]
    fn a_read_into_an_array_gives_the_bytes_at_a_place() {
        let path = env::temp_dir().join(format!("asterion-array-read-{}", process::id()));
        fs::write(&path, "abcdef").unwrap();
        let mut file = opened(path.to_str().unwrap());
        let array = file.read_now_array(3, 1).unwrap();
        assert_eq!(bytes::to_vec(array), b"bcd");
        objects::release(array);
        assert!(file.read_now_array(3, 6).is_none());
        assert_eq!(file.place(), Some(0));
        let empty = file.read_now_array(0, 0).unwrap();
        assert_eq!(bytes::len(empty), 0);
        objects::release(empty);
        fs::remove_file(path).unwrap();
    }
}
