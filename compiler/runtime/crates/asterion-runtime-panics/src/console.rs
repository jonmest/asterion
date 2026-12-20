//! Standard output.

use std::io::{self, Write};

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
