//! Standard output and standard error.

use std::io::{self, ErrorKind, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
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

/// How many bytes wait in the program for the end of their line, or a few more than that.
static BEGUN: AtomicUsize = AtomicUsize::new(0);

/// From how many bytes on a line is written before its end: what the standard library of Rust keeps.
const LINE: usize = 1024;

/// Writes to standard output.
///
/// # Errors
///
/// If the text, or some that waited, could not be written.
pub fn print(text: &[u8]) -> Result<(), Lost> {
    let mut output = io::stdout().lock();
    let (whole, begun) = lines(text);
    let before = if whole == 0 {
        BEGUN.load(Ordering::Relaxed)
    } else {
        0
    };
    let after = if before + begun < LINE {
        before + begun
    } else {
        begun % LINE
    };
    BEGUN.store(after, Ordering::Relaxed);
    let written = output.write_all(text);
    written.map_err(|error| lost(&error))
}

/// How many bytes of a text are in whole lines, and how many come after them.
fn lines(text: &[u8]) -> (usize, usize) {
    let whole = text.iter().rposition(|byte| *byte == b'\n');
    let whole = whole.map_or(0, |end| end + 1);
    (whole, text.len() - whole)
}

/// Prints a text if that does not wait for a reader, and gives nothing otherwise. Nobody else may print meanwhile.
pub fn print_now(text: &[u8]) -> Option<Result<(), Lost>> {
    if !*CAN_WAIT_OUT.get_or_init(|| can_wait(io::stdout().as_fd())) {
        return Some(print(text));
    }
    let has_room = || has_room(libc::STDOUT_FILENO, None);
    let begun = BEGUN.load(Ordering::Relaxed);
    let mut writes = writes(begun, text);
    if writes == Writes::More && begun > 0 && has_room() {
        // What waits for the end of its line goes first, and is a part of its own.
        if let Err(lost) = flush() {
            return Some(Err(lost));
        }
        writes = self::writes(0, text);
    }
    let is_now = match writes {
        Writes::Nothing => true,
        Writes::Once => has_room(),
        Writes::More => false,
    };
    is_now.then(|| print(text))
}

/// What the system gets when a text is printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writes {
    Nothing,
    /// One part that has room in a pipe if any has.
    Once,
    More,
}

fn writes(before: usize, text: &[u8]) -> Writes {
    let (whole, begun) = lines(text);
    if whole == 0 && before + begun < LINE {
        return Writes::Nothing;
    }
    let is_one_part = if before == 0 {
        text.len() <= libc::PIPE_BUF && (whole == 0 || begun < LINE)
    } else {
        whole > 0 && before + whole < LINE && begun < LINE
    };
    if is_one_part {
        Writes::Once
    } else {
        Writes::More
    }
}

/// Writes everything that waits to standard output.
///
/// # Errors
///
/// If it could not be written.
pub fn flush() -> Result<(), Lost> {
    let mut output = io::stdout().lock();
    BEGUN.store(0, Ordering::Relaxed);
    let written = output.flush();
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
    /// How long a line may be to keep its text and line break on the stack.
    const STACK: usize = 512;
    let length = text.len().saturating_add(1);
    if length <= STACK {
        let mut line = [0_u8; STACK];
        if let Some(place) = line.get_mut(..text.len()) {
            place.copy_from_slice(text);
            if let Some(last) = line.get_mut(text.len()) {
                *last = b'\n';
                if let Some(whole) = line.get(..length) {
                    print_error(whole);
                    return;
                }
            }
        }
    }
    let mut line = Vec::with_capacity(length);
    line.extend_from_slice(text);
    line.push(b'\n');
    print_error(&line);
}

/// Writes text to the standard error at once, without a line break (PRG-33), or not, as
/// `print_error_line`.
pub fn print_error(text: &[u8]) {
    write_error(text, false);
}

/// Writes error text. When `room_checked` is true, the caller checked that the first part fits.
fn write_error(text: &[u8], room_checked: bool) {
    let mut errors = io::stderr().lock();
    if !*CAN_WAIT_ERR.get_or_init(|| can_wait(io::stderr().as_fd())) {
        errors.write_all(text).ok();
        return;
    }
    let patience = Instant::now() + PATIENCE;
    let mut is_begun = false;
    let mut checked = room_checked;
    // More than this can wait for the reader also if there is room.
    for part in text.chunks(libc::PIPE_BUF) {
        let lost = LOST.load(Ordering::Relaxed);
        let fits = checked && lost == 0;
        checked = false;
        if !fits && !has_room(libc::STDERR_FILENO, (lost == 0).then_some(patience)) {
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
            let note = format!("the standard error was not read for a while: {count} lost");
            let note = notes::shown(Level::Warning, &note);
            errors.write_all(format!("{start}{note}").as_bytes()).ok();
        }
        errors.write_all(part).ok();
        is_begun = true;
    }
}

/// Writes text as `print_error` does if that does not wait for a reader, and gives nothing otherwise.
pub fn print_error_now(text: &[u8]) -> Option<()> {
    if !*CAN_WAIT_ERR.get_or_init(|| can_wait(io::stderr().as_fd())) {
        return Some(write_error(text, false));
    }
    if LOST.load(Ordering::Relaxed) > 0 {
        return Some(write_error(text, false));
    }
    if text.len() > libc::PIPE_BUF || !has_room(libc::STDERR_FILENO, None) {
        return None;
    }
    Some(write_error(text, true))
}

/// How many texts were lost since the reader of the standard error stopped reading.
static LOST: AtomicU64 = AtomicU64::new(0);

/// Whether the first lost text has its start there, so that a new line has to begin after it.
static IS_CUT: AtomicBool = AtomicBool::new(false);

/// Whether the standard output can wait for its reader.
static CAN_WAIT_OUT: OnceLock<bool> = OnceLock::new();

/// Whether the standard error can wait for its reader.
static CAN_WAIT_ERR: OnceLock<bool> = OnceLock::new();

/// How long one text waits for a reader of the standard error. After that, texts are lost at once
/// until it reads again: a program must not hang because nobody reads its log.
const PATIENCE: Duration = Duration::from_secs(1);

/// Whether an output is a pipe or a connection, whose reader can stop. Files always take more, and a terminal that a
/// person stopped with Ctrl-S holds a program on purpose.
fn can_wait(output: BorrowedFd<'_>) -> bool {
    // SAFETY: an all-zero `stat` is a valid value, and `fstat` writes it for the borrowed descriptor.
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: `output` is open while borrowed, and `stat` is valid for writing.
    if unsafe { libc::fstat(output.as_raw_fd(), &raw mut stat) } != 0 {
        return false;
    }
    let mode = stat.st_mode & libc::S_IFMT;
    mode == libc::S_IFIFO || mode == libc::S_IFSOCK
}

/// Whether an output takes at least `PIPE_BUF` bytes, now or until this time.
fn has_room(output: libc::c_int, until: Option<Instant>) -> bool {
    loop {
        let left = until.map_or(Duration::ZERO, |until| {
            until.saturating_duration_since(Instant::now())
        });
        let mut asked = libc::pollfd {
            fd: output,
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
    use std::fs::File;
    use std::io;
    use std::os::fd::AsFd;

    use super::{LINE, Writes, can_wait, reason, writes};

    // [PRG-11]
    #[test]
    fn it_is_known_whether_a_text_is_written_in_one_part() {
        let text = |length: usize, end: &str| format!("{}{end}", "x".repeat(length)).into_bytes();
        assert_eq!(writes(0, &text(10, "")), Writes::Nothing);
        assert_eq!(writes(LINE - 11, &text(10, "")), Writes::Nothing);
        assert_eq!(writes(LINE - 10, &text(10, "")), Writes::More);
        assert_eq!(writes(0, &text(4095, "\n")), Writes::Once);
        assert_eq!(writes(0, &text(4096, "\n")), Writes::More);
        assert_eq!(writes(5, &text(10, "\n")), Writes::Once);
        assert_eq!(writes(5, &text(LINE, "\n")), Writes::More);
        // What begins after the last line would be a part of its own.
        assert_eq!(
            writes(0, &[text(9, "\n"), text(LINE, "")].concat()),
            Writes::More
        );
        assert_eq!(writes(0, &text(LINE, "")), Writes::Once);
    }

    // [PRG-11]
    #[test]
    fn the_reason_of_the_system_is_a_part_of_a_sentence() {
        let full = io::Error::from_raw_os_error(libc::ENOSPC);
        assert_eq!(reason(&full), "no space left on device");
        assert_eq!(reason(&io::Error::other("Broken")), "broken");
    }

    // [PRG-172]
    #[test]
    fn only_a_pipe_or_connection_waits_for_its_reader() {
        let (reader, writer) = io::pipe().unwrap();
        assert!(can_wait(reader.as_fd()));
        assert!(can_wait(writer.as_fd()));
        let file = File::open("/dev/null").unwrap();
        assert!(!can_wait(file.as_fd()));
    }
}
