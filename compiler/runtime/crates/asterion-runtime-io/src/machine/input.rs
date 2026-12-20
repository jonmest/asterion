//! Standard input for `Console.read_line` and `Console.read_all` (PRG-11).

use std::io::{self, ErrorKind};
use std::sync::{Mutex, MutexGuard};

use asterion_runtime_panics::failure;
use asterion_runtime_values::{text, values};

/// What has been read from standard input and not used yet.
struct Input {
    /// The bytes that are read and not given to the program yet.
    bytes: Vec<u8>,
    /// Whether the input has ended.
    done: bool,
}

/// The standard input of the program.
static INPUT: Mutex<Input> = Mutex::new(Input {
    bytes: Vec::new(),
    done: false,
});

/// The next line without its line end, or `None` at the end, as an `Option[String]`.
#[must_use]
pub fn read_line() -> u64 {
    let mut input = lock();
    match take_line(&mut input) {
        Some(line) => {
            let string = decode(&line);
            values::fields(0, &[string], 1)
        }
        None => values::fields(1, &[], 0),
    }
}

/// The rest of the input, as a `String`.
#[must_use]
pub fn read_all() -> u64 {
    let mut input = lock();
    read_more_until_end(&mut input);
    let bytes: Vec<u8> = input.bytes.drain(..).collect();
    decode(&bytes)
}

/// The state of standard input, even if another thread panicked while it was locked.
fn lock() -> MutexGuard<'static, Input> {
    match INPUT.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Takes the next line from the input, without its line end.
fn take_line(input: &mut Input) -> Option<Vec<u8>> {
    loop {
        if let Some(position) = input.bytes.iter().position(|byte| *byte == b'\n') {
            let mut line: Vec<u8> = input.bytes.drain(..=position).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Some(line);
        }
        if input.done {
            if input.bytes.is_empty() {
                return None;
            }
            return Some(input.bytes.drain(..).collect());
        }
        read_more(input);
    }
}

/// Reads all bytes until the input ends.
fn read_more_until_end(input: &mut Input) {
    while !input.done {
        read_more(input);
    }
}

/// Reads one more part of the input into the state.
fn read_more(input: &mut Input) {
    let mut buffer = vec![0u8; 65536];
    loop {
        // SAFETY: `buffer` is a live mutable array, and `read` writes at most its length bytes
        // into it.
        let result = unsafe { libc::read(0, buffer.as_mut_ptr().cast(), buffer.len()) };
        if result > 0 {
            let count = usize::try_from(result).unwrap_or(0);
            input
                .bytes
                .extend_from_slice(buffer.get(..count).unwrap_or_default());
            return;
        }
        if result == 0 {
            input.done = true;
            return;
        }
        let error = io::Error::last_os_error();
        if error.kind() == ErrorKind::Interrupted {
            continue;
        }
        failure::panic(&format!("cannot read standard input: {error}"));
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

    use super::{Input, decode, take_line};

    #[test]
    fn a_line_ends_with_a_line_feed_and_a_carriage_return_is_dropped() {
        let mut input = Input {
            bytes: b"a\r\nb\nlast".to_vec(),
            done: true,
        };
        assert_eq!(take_line(&mut input), Some(b"a".to_vec()));
        assert_eq!(take_line(&mut input), Some(b"b".to_vec()));
        assert_eq!(take_line(&mut input), Some(b"last".to_vec()));
        assert_eq!(take_line(&mut input), None);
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
