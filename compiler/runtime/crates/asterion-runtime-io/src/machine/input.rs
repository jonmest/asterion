//! Standard input for `Console.read_line`, `read_bytes`, and `read_secret` (PRG-11).

use std::io::{self, ErrorKind};
use std::mem;
use std::sync::{Mutex, MutexGuard};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{bytes, text, values};
use tokio::sync::watch;

use super::terminal;
use crate::reactor::{self, Waited, Work};
use crate::results;

/// What has been read from standard input and not used yet.
struct Input {
    /// The bytes that were read.
    bytes: Vec<u8>,
    /// How many of them were given to the program.
    start: usize,
    /// How many of those after `start` were looked at and have no line end, so that a long line is looked at once.
    searched: usize,
    /// Whether the input has ended.
    done: bool,
    /// How many parts were read so far.
    parts: u64,
    /// Has the end of the read that a thread waits for now.
    reading: Option<watch::Receiver<Option<Read>>>,
}

/// How a read of a part ended.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Read {
    Whole,
    /// It failed for this reason.
    Failed(String),
}

/// The standard input of the program. It is locked only for a moment, never while a thread waits
/// for input.
static INPUT: Mutex<Input> = Mutex::new(Input::new());

impl Input {
    const fn new() -> Self {
        Self {
            bytes: Vec::new(),
            start: 0,
            searched: 0,
            done: false,
            parts: 0,
            reading: None,
        }
    }

    /// The bytes that the program does not have yet.
    fn unread(&self) -> &[u8] {
        self.bytes.get(self.start..).unwrap_or_default()
    }

    /// Takes the first `count` bytes that the program does not have yet, or all if there are fewer.
    fn take(&mut self, count: usize) -> Vec<u8> {
        self.searched = 0;
        if self.start == 0 && count >= self.bytes.len() {
            return mem::take(&mut self.bytes);
        }
        let unread = self.unread();
        let taken = unread.get(..count).unwrap_or(unread).to_vec();
        self.start = self.start.saturating_add(taken.len());
        taken
    }

    /// Adds what was read, which is nothing at the end.
    fn add(&mut self, part: &[u8]) {
        self.bytes.drain(..self.start);
        self.start = 0;
        self.bytes.extend_from_slice(part);
        self.done = part.is_empty();
        self.parts += 1;
    }
}

/// The next line without its line end, or `None` at the end, as an `Option[String]`.
#[must_use]
pub fn read_line() -> Pair {
    results::answer(taken(take_line), |line| match line {
        Line::Text(line) => {
            let string = decode(&line);
            values::fields(0, &[string], 1)
        }
        Line::End => values::fields(1, &[], 0),
    })
}

/// The next bytes, at most `count` and none at the end, as an `Array[u8]`.
#[must_use]
pub fn read_bytes(count: u64) -> Pair {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    results::answer(taken(|input| take_bytes(input, count)), |bytes| {
        bytes::array(&bytes)
    })
}

/// `read_line` while the terminal does not show what is typed.
#[must_use]
pub fn read_secret() -> Pair {
    let hidden = terminal::Hidden::start();
    let line = read_line();
    drop(hidden);
    line
}

/// The state of standard input, even if another thread panicked while it was locked.
fn lock() -> MutexGuard<'static, Input> {
    match INPUT.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// What `take` takes from the input, as soon as enough of it was read. The task takes it itself, so
/// one that is cancelled while it waits takes nothing, and what comes later stays for the next one.
fn taken<T>(take: impl Fn(&mut Input) -> Option<T>) -> Waited<T> {
    loop {
        let parts = {
            let mut input = lock();
            if let Some(found) = take(&mut input) {
                return Waited::Done(found);
            }
            input.parts
        };
        match reactor::wait(Work::Input, more_than(parts)) {
            Waited::Done(Read::Whole) => {}
            Waited::Done(Read::Failed(why)) => {
                failure::panic(&format!("cannot read standard input: {why}"))
            }
            Waited::Stopped(stop) => return Waited::Stopped(stop),
        }
    }
}

/// What a read of a line gives.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    /// The line without its line end.
    Text(Vec<u8>),
    /// The input has ended.
    End,
}

/// The next line of the input, or `None` if more has to be read first.
fn take_line(input: &mut Input) -> Option<Line> {
    let mut new = input.unread().iter().skip(input.searched);
    if let Some(position) = new.position(|byte| *byte == b'\n') {
        let end = input.searched.saturating_add(position).saturating_add(1);
        let mut line = input.take(end);
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        return Some(Line::Text(line));
    }
    input.searched = input.unread().len();
    if !input.done {
        return None;
    }
    let rest = input.take(usize::MAX);
    Some(if rest.is_empty() {
        Line::End
    } else {
        Line::Text(rest)
    })
}

/// The next bytes of the input, or `None` if more have to be read first.
fn take_bytes(input: &mut Input, count: usize) -> Option<Vec<u8>> {
    if input.unread().is_empty() && !input.done && count > 0 {
        return None;
    }
    Some(input.take(count))
}

/// Waits until the input has more than this many parts. Nothing ends a read of the system before something comes, so
/// one thread reads for all who wait, and goes on when they stop waiting. A thread for each of them would be gone for
/// good, and files and databases need the same threads.
async fn more_than(parts: u64) -> Read {
    let mut reading = {
        let mut input = lock();
        if input.parts != parts {
            return Read::Whole;
        }
        input.reading.get_or_insert_with(begin_reading).clone()
    };
    let ended = reading.wait_for(Option::is_some).await;
    let ended = ended.ok().and_then(|ended| ended.clone());
    ended.unwrap_or_else(|| Read::Failed("its thread stopped".to_owned()))
}

/// Has a thread read the next part.
fn begin_reading() -> watch::Receiver<Option<Read>> {
    let (sender, reading) = watch::channel(None);
    drop(reactor::tokio().spawn_blocking(move || {
        let read = read_part();
        let mut input = lock();
        input.reading = None;
        let ended = match read {
            Ok(part) => {
                input.add(&part);
                Read::Whole
            }
            Err(error) => Read::Failed(error.to_string()),
        };
        drop(input);
        sender.send_replace(Some(ended));
    }));
    reading
}

/// Reads what comes next, which is nothing at the end.
fn read_part() -> io::Result<Vec<u8>> {
    let mut buffer = vec![0u8; 65536];
    loop {
        // SAFETY: `buffer` is a live mutable array, and `read` writes at most its length bytes
        // into it.
        let result = unsafe { libc::read(0, buffer.as_mut_ptr().cast(), buffer.len()) };
        if let Ok(count) = usize::try_from(result) {
            buffer.truncate(count);
            return Ok(buffer);
        }
        let error = io::Error::last_os_error();
        if error.kind() != ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Text from bytes of UTF-8, where a part that is not UTF-8 becomes U+FFFD. U+FEFF stays, as in the
/// lines of a file: only who reads the whole text knows whether it is a mark at its start.
fn decode(bytes: &[u8]) -> u64 {
    text::new(&String::from_utf8_lossy(bytes))
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::text;

    use super::{Input, Line, decode, take_bytes, take_line};

    #[test]
    fn a_line_ends_with_a_line_feed_and_a_carriage_return_is_dropped() {
        let mut input = Input::new();
        input.add(b"a\r\nb\nlast");
        assert_eq!(take_line(&mut input), Some(Line::Text(b"a".to_vec())));
        assert_eq!(take_line(&mut input), Some(Line::Text(b"b".to_vec())));
        assert_eq!(take_line(&mut input), None);
        input.done = true;
        assert_eq!(take_line(&mut input), Some(Line::Text(b"last".to_vec())));
        assert_eq!(take_line(&mut input), Some(Line::End));
    }

    #[test]
    fn a_long_line_in_many_parts_is_looked_at_once() {
        let mut input = Input::new();
        input.add(b"a\nlong ");
        assert_eq!(take_line(&mut input), Some(Line::Text(b"a".to_vec())));
        assert_eq!(take_line(&mut input), None);
        assert_eq!(input.searched, 5);
        input.add(b"line");
        assert_eq!(take_line(&mut input), None);
        assert_eq!(input.searched, 9);
        // Who reads bytes in between takes some of those that were looked at.
        assert_eq!(take_bytes(&mut input, 5), Some(b"long ".to_vec()));
        input.add(b"\r\nlast");
        assert_eq!(take_line(&mut input), Some(Line::Text(b"line".to_vec())));
        assert_eq!(take_line(&mut input), None);
        assert_eq!(take_bytes(&mut input, 100), Some(b"last".to_vec()));
        assert_eq!(take_bytes(&mut input, 1), None);
        input.add(b"");
        assert_eq!(take_line(&mut input), Some(Line::End));
    }

    #[test]
    fn a_part_that_is_not_utf8_is_marked_and_nothing_is_left_out() {
        let with_mark = decode(&[0xef, 0xbb, 0xbf, b'a']);
        assert_eq!(text::string(with_mark), "\u{feff}a");
        objects::release(with_mark);
        let wrong = decode(&[0xff, b'c']);
        assert_eq!(text::string(wrong), "\u{fffd}c");
        objects::release(wrong);
    }
}
