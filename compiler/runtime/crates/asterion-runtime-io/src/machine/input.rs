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
    /// The bytes that are read and not given to the program yet.
    bytes: Vec<u8>,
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
static INPUT: Mutex<Input> = Mutex::new(Input {
    bytes: Vec::new(),
    done: false,
    parts: 0,
    reading: None,
});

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
    if let Some(position) = input.bytes.iter().position(|byte| *byte == b'\n') {
        let mut line: Vec<u8> = input.bytes.drain(..=position).collect();
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        return Some(Line::Text(line));
    }
    if !input.done {
        return None;
    }
    let rest: Vec<u8> = input.bytes.drain(..).collect();
    Some(if rest.is_empty() {
        Line::End
    } else {
        Line::Text(rest)
    })
}

/// The next bytes of the input, or `None` if more have to be read first.
fn take_bytes(input: &mut Input, count: usize) -> Option<Vec<u8>> {
    if input.bytes.is_empty() && !input.done && count > 0 {
        return None;
    }
    let count = count.min(input.bytes.len());
    if count == input.bytes.len() {
        return Some(mem::take(&mut input.bytes));
    }
    Some(input.bytes.drain(..count).collect())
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
                input.bytes.extend_from_slice(&part);
                input.done = part.is_empty();
                input.parts += 1;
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

/// Text from bytes of UTF-8, where leading bytes of a byte order mark are left out and a part
/// that is not UTF-8 becomes U+FFFD, as the JavaScript runtime reads them.
fn decode(bytes: &[u8]) -> u64 {
    let without_bom = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    text::new(&String::from_utf8_lossy(without_bom))
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::text;

    use super::{Input, Line, decode, take_line};

    #[test]
    fn a_line_ends_with_a_line_feed_and_a_carriage_return_is_dropped() {
        let mut input = Input {
            bytes: b"a\r\nb\nlast".to_vec(),
            done: false,
            parts: 1,
            reading: None,
        };
        assert_eq!(take_line(&mut input), Some(Line::Text(b"a".to_vec())));
        assert_eq!(take_line(&mut input), Some(Line::Text(b"b".to_vec())));
        assert_eq!(take_line(&mut input), None);
        input.done = true;
        assert_eq!(take_line(&mut input), Some(Line::Text(b"last".to_vec())));
        assert_eq!(take_line(&mut input), Some(Line::End));
    }

    #[test]
    fn a_part_that_is_not_utf8_and_a_bom_are_read_like_javascript() {
        let with_bom = decode(&[0xef, 0xbb, 0xbf, b'a']);
        assert_eq!(text::string(with_bom), "a");
        objects::release(with_bom);
        let wrong = decode(&[0xff, b'c']);
        assert_eq!(text::string(wrong), "\u{fffd}c");
        objects::release(wrong);
    }
}
