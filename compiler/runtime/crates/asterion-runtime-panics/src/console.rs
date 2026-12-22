//! Standard output and standard error.

use std::io::{self, IsTerminal, Write};

/// What comes after the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// A line break.
    Line,
    /// Nothing.
    Nothing,
}

/// Writes text to standard output. A program whose output is closed goes on without it.
pub fn print(text: &[u8], ending: Ending) {
    let mut output = io::stdout().lock();
    let written = output.write_all(text);
    let ended = match ending {
        Ending::Line => output.write_all(b"\n"),
        Ending::Nothing => Ok(()),
    };
    written.and(ended).ok();
}

/// Writes everything that waits to standard output.
pub fn flush() {
    io::stdout().lock().flush().ok();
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
