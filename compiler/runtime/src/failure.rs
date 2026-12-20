//! How a program ends when something goes wrong: panics, and the check that no object was left.

use std::env;
use std::process;
use std::sync::atomic::{AtomicI32, Ordering};

use crate::table::Pair;
use crate::{caught, console, objects, text};

/// The exit code of a program that panicked (PRG-05).
pub(crate) const PANICKED: i32 = 101;

/// The exit code of a program that failed: a failure that no handler of the program caught ended
/// `main` (PRG-05).
pub(crate) const FAILED: i32 = 1;

/// The exit code of a program that left objects alive while they were checked.
pub(crate) const OBJECTS_LEFT: i32 = 3;

/// The file that a test sends the message of its panic to, or -1 outside of tests.
static TEST_PIPE: AtomicI32 = AtomicI32::new(-1);

/// Sends the message of a later panic to this file instead of standard error.
pub(crate) fn report_to(file: i32) {
    TEST_PIPE.store(file, Ordering::Relaxed);
}

/// Stops the program with a message (EXP-34).
pub(crate) fn panic(message: &str) -> ! {
    caught::leave(message);
    console::flush();
    let pipe = TEST_PIPE.load(Ordering::Relaxed);
    if pipe >= 0 {
        write_all(pipe, message.as_bytes());
        end(PANICKED);
    }
    eprintln!("panic: {message}");
    end(PANICKED)
}

/// Stops the program with a message from a signal handler. It writes the message with `write` only.
/// Before it, it writes the text that waits in standard output, as `panic` does. The lock of
/// standard output can be taken again by the thread that holds it, so this does not wait forever.
pub(crate) fn panic_from_signal(message: &'static [u8]) -> ! {
    caught::leave_from_signal(message);
    console::flush();
    let pipe = TEST_PIPE.load(Ordering::Relaxed);
    if pipe >= 0 {
        write_all(pipe, message);
    } else {
        write_all(2, b"panic: ");
        write_all(2, message);
        write_all(2, b"\n");
    }
    // SAFETY: `_exit` ends the process at once and is safe in a signal handler.
    unsafe { libc::_exit(PANICKED) }
}

/// Stops the program with a message and the place in the code, if it has one.
pub(crate) fn panic_at(message: &str, place: u64) -> ! {
    if place == 0 {
        panic(message)
    }
    panic(&format!("{message}\n  {}", text::string(place)))
}

/// The message of a failure that ended `main` or a test, from what its function gave back: a
/// stop signal, with the text of the failure as the value (ARC-26). The text is let go of.
pub(crate) fn failed(ended: Pair) -> Option<String> {
    if ended.status == 0 {
        return None;
    }
    let message = text::string(ended.value);
    objects::release(ended.value);
    Some(message)
}

/// Ends the process after writing everything that waits.
pub(crate) fn end(code: i32) -> ! {
    console::flush();
    process::exit(code)
}

/// Whether the objects are checked at the end, because `ASTERION_CHECK_OBJECTS` is set.
pub(crate) fn checks_objects() -> bool {
    env::var_os("ASTERION_CHECK_OBJECTS").is_some_and(|value| value != "0")
}

/// The message about objects that are still alive, if there are any.
pub(crate) fn objects_left() -> Option<String> {
    let (alive, made) = objects::alive();
    if caught::happened() {
        // A caught panic left the objects of its code alive on purpose (decision 0029).
        if alive != 0 {
            eprintln!("note: a panic was caught, so {alive} objects that it left are not counted");
        }
        return None;
    }
    (alive != 0).then(|| format!("objects still alive: {alive} of {made}"))
}

/// Writes all bytes to a file that the process has open.
pub(crate) fn write_all(file: i32, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: `bytes` is a valid slice, and `write` reads at most its length from it.
        let written = unsafe { libc::write(file, bytes.as_ptr().cast(), bytes.len()) };
        let Ok(written) = usize::try_from(written) else {
            return;
        };
        bytes = bytes.get(written..).unwrap_or_default();
    }
}
