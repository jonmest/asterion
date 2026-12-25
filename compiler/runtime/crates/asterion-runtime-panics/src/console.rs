//! Standard output and standard error.

use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::FileTypeExt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::notes::{self, Level};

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
pub fn print(text: &[u8]) -> Result<(), Lost> {
    let written = io::stdout().lock().write_all(text);
    written.map_err(|error| lost(&error))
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
        let line = format!("error: cannot write to the standard output: {why}");
        notes::say(Level::Error, &line);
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
    let patience = Instant::now() + PATIENCE;
    let mut is_begun = false;
    // More than this can wait for the reader also if there is room.
    for part in text.chunks(libc::PIPE_BUF) {
        let lost = LOST.load(Ordering::Relaxed);
        if !has_room((lost == 0).then_some(patience)) {
            LOST.fetch_add(1, Ordering::Relaxed);
            IS_CUT.fetch_or(is_begun, Ordering::Relaxed);
            return;
        }
        if lost > 0 {
            LOST.store(0, Ordering::Relaxed);
            let start = if IS_CUT.swap(false, Ordering::Relaxed) {
                "\n"
            } else {
                ""
            };
            let count = match lost {
                1 => "1 text is".to_owned(),
                _ => format!("{lost} texts are"),
            };
            let note = format!("nobody read the standard error for a while: {count} lost");
            let note = notes::shown(Level::Warning, &note);
            errors.write_all(format!("{start}{note}").as_bytes()).ok();
        }
        errors.write_all(part).ok();
        is_begun = true;
    }
}

/// Writes text of the program to the standard error, as `print_error`. What the runtime library says has the
/// style of the log of the program from then on.
pub fn print_error_of_program(text: &[u8]) {
    notes::follow(text);
    print_error(text);
}

/// How many texts were lost since the reader of the standard error stopped reading.
static LOST: AtomicU64 = AtomicU64::new(0);

/// Whether the first lost text has its start there, so that a new line has to begin after it.
static IS_CUT: AtomicBool = AtomicBool::new(false);

/// Whether the standard error is a pipe or a connection, whose reader can stop. Files always take
/// more, and a terminal that a person stopped with Ctrl-S holds a program on purpose.
static CAN_WAIT: OnceLock<bool> = OnceLock::new();

/// How long one text waits for a reader of the standard error. After that, texts are lost at once
/// until it reads again: a program must not hang because nobody reads its log.
const PATIENCE: Duration = Duration::from_secs(1);

fn can_wait() -> bool {
    let kind = || {
        let errors = File::from(io::stderr().as_fd().try_clone_to_owned().ok()?);
        Some(errors.metadata().ok()?.file_type())
    };
    kind().is_some_and(|kind| kind.is_fifo() || kind.is_socket())
}

/// Whether the standard error takes at least `PIPE_BUF` bytes, now or until this time.
fn has_room(until: Option<Instant>) -> bool {
    loop {
        let left = until.map_or(Duration::ZERO, |until| {
            until.saturating_duration_since(Instant::now())
        });
        let mut asked = libc::pollfd {
            fd: libc::STDERR_FILENO,
            events: libc::POLLOUT,
            revents: 0,
        };
        let millis = i32::try_from(left.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: `asked` is one entry, and lives until the call is over.
        let count = unsafe { libc::poll(&raw mut asked, 1, millis) };
        // A profile of the processor interrupts the program with signals, and has to ask again. After any
        // other mistake, writing says what is wrong.
        if count >= 0 || io::Error::last_os_error().kind() != ErrorKind::Interrupted {
            return count != 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::reason;

    // [PRG-11]
    #[test]
    fn the_reason_of_the_system_is_a_part_of_a_sentence() {
        let full = io::Error::from_raw_os_error(libc::ENOSPC);
        assert_eq!(reason(&full), "no space left on device");
        assert_eq!(reason(&io::Error::other("Broken")), "broken");
    }
}
