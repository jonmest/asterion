//! Standard output and standard error.

use std::fs::File;
use std::io::{self, ErrorKind, IoSlice, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::FileTypeExt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// What comes after the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// A line break.
    Line,
    /// Nothing.
    Nothing,
}

/// Why text for the standard output was lost (PRG-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    /// Nobody reads it any more.
    Closed,
    /// Another reason, such as a full disk, which the first loss wrote to the standard error.
    Failed,
}

/// Whether the standard error says already that text for the standard output was lost.
static SAID: AtomicBool = AtomicBool::new(false);

/// Writes to standard output.
///
/// # Errors
///
/// If the text, or some that waited, could not be written.
pub fn print(text: &[u8], ending: Ending) -> Result<(), Lost> {
    let written = {
        let mut output = io::stdout().lock();
        match ending {
            Ending::Line => write_line(&mut output, text),
            Ending::Nothing => output.write_all(text),
        }
    };
    written.map_err(|error| lost(&error))
}

/// Writes text and a line break, with one call of the system if that one takes all of it.
fn write_line(output: &mut impl Write, text: &[u8]) -> io::Result<()> {
    let end = b"\n";
    let count = loop {
        match output.write_vectored(&[IoSlice::new(text), IoSlice::new(end)]) {
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            written => break written?,
        }
    };
    if count > text.len() {
        return Ok(());
    }
    output.write_all(text.get(count..).unwrap_or_default())?;
    output.write_all(end)
}

/// Writes everything that waits to standard output.
///
/// # Errors
///
/// If it could not be written.
pub fn flush() -> Result<(), Lost> {
    let written = io::stdout().lock().flush();
    written.map_err(|error| lost(&error))
}

/// Why text was lost. If somebody may still want it, the standard error says so, once.
fn lost(error: &io::Error) -> Lost {
    if error.kind() == ErrorKind::BrokenPipe {
        return Lost::Closed;
    }
    if !SAID.swap(true, Ordering::Relaxed) {
        let why = reason(error);
        print_error_line(format!("error: cannot write to the standard output: {why}").as_bytes());
    }
    Lost::Failed
}

/// The text of the system for an error, as part of a sentence: without its number, and with a small
/// letter at the start.
fn reason(error: &io::Error) -> String {
    let text = error.to_string();
    let text = text
        .split_once(" (os error")
        .map_or(&*text, |(text, _)| text);
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_ascii_lowercase());
    first.into_iter().chain(letters).collect()
}

/// Writes text and a line break to the standard error with one call of the system, so that lines
/// of several tasks and programs do not mix (PRG-33). A program goes on without its standard error if
/// that is closed or full, or if nobody reads it (PRG-172).
pub fn print_error_line(text: &[u8]) {
    let mut line = Vec::with_capacity(text.len().saturating_add(1));
    line.extend_from_slice(text);
    line.push(b'\n');
    print_error(&line);
}

/// Writes text to the standard error at once, without a line break (PRG-33), or not, as
/// `print_error_line`.
pub fn print_error(text: &[u8]) {
    let mut errors = io::stderr().lock();
    if !*CAN_WAIT.get_or_init(can_wait) {
        errors.write_all(text).ok();
        return;
    }
    let lost = LOST.load(Ordering::Relaxed);
    // More than this can wait for the reader also if there is room.
    for part in text.chunks(libc::PIPE_BUF) {
        if !has_room(if lost == 0 { PATIENCE } else { 0 }) {
            LOST.fetch_add(1, Ordering::Relaxed);
            return;
        }
        if LOST.swap(0, Ordering::Relaxed) > 0 {
            let note =
                format!("nobody read the standard error for a while: {lost} texts are lost\n");
            errors.write_all(note.as_bytes()).ok();
        }
        errors.write_all(part).ok();
    }
}

/// How many texts were lost since the reader of the standard error stopped reading.
static LOST: AtomicU64 = AtomicU64::new(0);

/// Whether the standard error is a pipe or a connection, whose reader can stop. Files always take
/// more, and a terminal that a person stopped with Ctrl-S holds a program on purpose.
static CAN_WAIT: OnceLock<bool> = OnceLock::new();

/// How long a reader of the standard error may stop, in milliseconds. After that, texts are lost at
/// once until it reads again: a program must not hang because nobody reads its log.
const PATIENCE: i32 = 1000;

fn can_wait() -> bool {
    let kind = || {
        let errors = File::from(io::stderr().as_fd().try_clone_to_owned().ok()?);
        Some(errors.metadata().ok()?.file_type())
    };
    kind().is_some_and(|kind| kind.is_fifo() || kind.is_socket())
}

/// Whether the standard error takes at least `PIPE_BUF` bytes, now or within this time.
fn has_room(millis: i32) -> bool {
    let mut asked = libc::pollfd {
        fd: libc::STDERR_FILENO,
        events: libc::POLLOUT,
        revents: 0,
    };
    // SAFETY: `asked` is one entry, and lives until the call is over.
    let count = unsafe { libc::poll(&raw mut asked, 1, millis) };
    // After a mistake, writing says what is wrong.
    count != 0
}

#[cfg(test)]
mod tests {
    use std::io::{self, ErrorKind, IoSlice, Write};

    use super::{reason, write_line};

    /// Takes only so many bytes at a time, and is interrupted before the first.
    struct Slow {
        most: usize,
        is_interrupted: bool,
        written: Vec<u8>,
    }

    impl Write for Slow {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let part = bytes.get(..self.most).unwrap_or(bytes);
            self.written.extend_from_slice(part);
            Ok(part.len())
        }

        fn write_vectored(&mut self, parts: &[IoSlice<'_>]) -> io::Result<usize> {
            if !self.is_interrupted {
                self.is_interrupted = true;
                return Err(ErrorKind::Interrupted.into());
            }
            let all: Vec<u8> = parts.iter().flat_map(|part| part.iter().copied()).collect();
            self.write(&all)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    // [PRG-11]
    #[test]
    fn a_line_is_whole_however_little_is_taken_at_a_time() {
        for text in ["", "tea", "a longer line"] {
            for most in 1..20 {
                let mut slow = Slow {
                    most,
                    is_interrupted: false,
                    written: Vec::new(),
                };
                assert!(write_line(&mut slow, text.as_bytes()).is_ok());
                assert_eq!(slow.written, format!("{text}\n").as_bytes(), "{most}");
            }
        }
    }

    // [PRG-11]
    #[test]
    fn the_reason_of_the_system_is_a_part_of_a_sentence() {
        let full = io::Error::from_raw_os_error(libc::ENOSPC);
        assert_eq!(reason(&full), "no space left on device");
        assert_eq!(reason(&io::Error::other("Broken")), "broken");
    }
}
