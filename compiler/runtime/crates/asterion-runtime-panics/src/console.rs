//! Standard output and standard error.

use std::io::{self, ErrorKind, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};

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

/// Writes text to standard output.
///
/// # Errors
///
/// If the text, or some that waited, could not be written.
pub fn print(text: &[u8], ending: Ending) -> Result<(), Lost> {
    let written = {
        let mut output = io::stdout().lock();
        let written = output.write_all(text);
        written.and_then(|()| match ending {
            Ending::Line => output.write_all(b"\n"),
            Ending::Nothing => Ok(()),
        })
    };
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
/// of several tasks and programs do not mix (PRG-33). A program whose standard error is closed goes
/// on without it.
pub fn print_error_line(text: &[u8]) {
    let mut line = Vec::with_capacity(text.len().saturating_add(1));
    line.extend_from_slice(text);
    line.push(b'\n');
    io::stderr().lock().write_all(&line).ok();
}

/// Writes text to the standard error at once, without a line break (PRG-33). A program whose standard
/// error is closed goes on without it.
pub fn print_error(text: &[u8]) {
    io::stderr().lock().write_all(text).ok();
}

/// Whether a person sees the standard output in a terminal.
#[must_use]
pub fn is_output_terminal() -> bool {
    io::stdout().is_terminal()
}

/// Whether a person sees the standard error in a terminal.
#[must_use]
pub fn is_error_terminal() -> bool {
    io::stderr().is_terminal()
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
