//! Standard input for `Console.read_line`, `read_bytes`, and `read_secret` (PRG-11).

use std::io;
use std::sync::{Mutex, MutexGuard};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{bytes, text, values};
use tokio::sync::watch;

use super::{filling, terminal};
use crate::reactor::{self, Waited, Work};
use crate::results;

/// The most that one read of the system takes.
const PART: usize = 65536;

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

    /// Notes that the program got `count` of the bytes that were looked at.
    fn given(&mut self, count: usize) {
        self.searched = 0;
        if self.start == 0 && count >= self.bytes.len() {
            self.bytes.clear();
        } else {
            self.start = self.start.saturating_add(count);
        }
    }

    /// Adds what was read, which is nothing at the end.
    fn add(&mut self, part: impl Into<Vec<u8>>) {
        let part = part.into();
        self.bytes.drain(..self.start);
        self.start = 0;
        self.done = part.is_empty();
        if self.bytes.is_empty() {
            self.bytes = part;
        } else {
            self.bytes.extend(part);
        }
        self.parts += 1;
    }
}

/// The next line without its line end, or `None` at the end, as an `Option[String]`.
#[must_use]
pub fn read_line() -> Pair {
    results::answer(taken(take_line_text), |line| match line {
        TakenLine::Text(text) => values::fields(0, &[text], 1),
        TakenLine::End => values::fields(1, &[], 0),
    })
}

/// The next bytes, at most `count` and none at the end, as an `Array[u8]`.
#[must_use]
pub fn read_bytes(count: u64) -> Pair {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    results::answer(
        taken(move |input| take_bytes_array(input, count)),
        results::ok_object,
    )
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
enum TakenLine {
    /// The line without its line end.
    Text(u64),
    /// The input has ended.
    End,
}

/// The next line of the input as text, or `None` if more has to be read first.
fn take_line_text(input: &mut Input) -> Option<TakenLine> {
    let mut new = input.unread().iter().skip(input.searched);
    if let Some(position) = new.position(|byte| *byte == b'\n') {
        let without_end = input.searched.saturating_add(position);
        let end = without_end.saturating_add(1);
        let line = input.unread().get(..without_end).unwrap_or_default();
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let text = decode(line);
        input.given(end);
        return Some(TakenLine::Text(text));
    }
    input.searched = input.unread().len();
    if !input.done {
        return None;
    }
    let rest = input.unread();
    if rest.is_empty() {
        input.given(0);
        return Some(TakenLine::End);
    }
    let text = decode(rest);
    let length = rest.len();
    input.given(length);
    Some(TakenLine::Text(text))
}

/// The next bytes of the input as an array, or `None` if more have to be read first.
fn take_bytes_array(input: &mut Input, count: usize) -> Option<u64> {
    if input.unread().is_empty() && !input.done && count > 0 {
        return None;
    }
    let unread = input.unread();
    let taken = unread.get(..count).unwrap_or(unread);
    let length = taken.len();
    let array = bytes::array(taken);
    input.given(length);
    Some(array)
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
                input.add(part);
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
    let mut part = Vec::new();
    filling::read(&io::stdin(), &mut part, PART, None)?;
    Ok(part)
}

/// Text from bytes of UTF-8, where a part that is not UTF-8 becomes U+FFFD. U+FEFF stays, as in the
/// lines of a file: only who reads the whole text knows whether it is a mark at its start.
fn decode(bytes: &[u8]) -> u64 {
    text::new(&String::from_utf8_lossy(bytes))
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::{bytes, text};

    use super::{Input, TakenLine, decode, take_bytes_array, take_line_text};

    fn line_of(input: &mut Input) -> Option<String> {
        match take_line_text(input)? {
            TakenLine::Text(text) => {
                let line = text::string(text);
                objects::release(text);
                Some(line)
            }
            TakenLine::End => Some(String::new()),
        }
    }

    #[test]
    fn a_line_ends_with_a_line_feed_and_a_carriage_return_is_dropped() {
        let mut input = Input::new();
        input.add(b"a\r\nb\nlast");
        assert_eq!(line_of(&mut input), Some("a".to_owned()));
        assert_eq!(line_of(&mut input), Some("b".to_owned()));
        assert_eq!(line_of(&mut input), None);
        input.done = true;
        assert_eq!(line_of(&mut input), Some("last".to_owned()));
        assert_eq!(line_of(&mut input), Some(String::new()));
        assert!(matches!(take_line_text(&mut input), Some(TakenLine::End)));
    }

    #[test]
    fn a_long_line_in_many_parts_is_looked_at_once() {
        let mut input = Input::new();
        input.add(b"a\nlong ");
        assert_eq!(line_of(&mut input), Some("a".to_owned()));
        assert_eq!(line_of(&mut input), None);
        assert_eq!(input.searched, 5);
        input.add(b"line");
        assert_eq!(line_of(&mut input), None);
        assert_eq!(input.searched, 9);
        // Who reads bytes in between takes some of those that were looked at.
        let bytes = take_bytes_array(&mut input, 5).unwrap();
        assert_eq!(bytes::to_vec(bytes), b"long ");
        objects::release(bytes);
        input.add(b"\r\nlast");
        assert_eq!(line_of(&mut input), Some("line".to_owned()));
        assert_eq!(line_of(&mut input), None);
        let bytes = take_bytes_array(&mut input, 100).unwrap();
        assert_eq!(bytes::to_vec(bytes), b"last");
        objects::release(bytes);
        assert!(take_bytes_array(&mut input, 1).is_none());
        input.add(b"");
        assert!(matches!(take_line_text(&mut input), Some(TakenLine::End)));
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
