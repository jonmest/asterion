//! Calls from the lowest part of the runtime library to the parts above it (decision 0030).
//!
//! Objects and fibers have to panic, and freeing a value of a task has to tell the tasks, but
//! panics and tasks use objects. So the start program hands those functions down once, before
//! anything else runs, and the lower parts call them here. A panic is the slow path, and only
//! values of the runtime library tell the tasks, so going through a pointer costs nothing that
//! can be measured.
//!
//! If nothing was installed, as in a test of a lower part that forgot to, each call writes what
//! happened to standard error and ends the process with the exit code of a panic, so that the
//! mistake cannot go unseen.

use std::ffi::c_void;
use std::sync::OnceLock;

/// The functions that the start program hands down.
#[derive(Debug, Clone, Copy)]
pub struct Upward {
    /// Stops the program with a message, or leaves the code of `catch_panic`.
    pub panic: fn(&str) -> !,
    /// The same from a signal handler, with the third argument of the handler, which says what the
    /// signal interrupted: it does not allocate.
    pub panic_from_signal: fn(&'static [u8], *const c_void) -> !,
    /// Puts the addresses that the calls of the program which have not ended come back to into the
    /// array, the innermost first, and gives back how many there are.
    pub calls: fn(&mut [u64]) -> usize,
    /// Lets go of what a value of the runtime library holds, when its object is freed.
    pub native_freed: fn(u64),
}

/// The functions, once installed. Reading them is one atomic load, which a signal handler may do.
static INSTALLED: OnceLock<Upward> = OnceLock::new();

/// Hands the functions down. Only the first call counts.
pub fn install(upward: Upward) {
    INSTALLED.get_or_init(|| upward);
}

/// Stops the program with a message (EXP-34).
pub fn panic(message: &str) -> ! {
    match INSTALLED.get() {
        Some(upward) => (upward.panic)(message),
        None => not_installed(message.as_bytes()),
    }
}

/// Stops the program with a message from a signal handler.
pub fn panic_from_signal(message: &'static [u8], context: *const c_void) -> ! {
    match INSTALLED.get() {
        Some(upward) => (upward.panic_from_signal)(message, context),
        None => not_installed(message),
    }
}

/// The calls of the program that have not ended: how many, after putting them into the array.
#[must_use]
pub fn calls(into: &mut [u64]) -> usize {
    INSTALLED.get().map_or(0, |upward| (upward.calls)(into))
}

/// Tells the tasks that a value of the runtime library was freed.
pub fn native_freed(object: u64) {
    match INSTALLED.get() {
        Some(upward) => (upward.native_freed)(object),
        None => not_installed(b"a value of the runtime library was freed"),
    }
}

/// Writes the message and why it cannot be handled, and ends the process. It only writes, so a
/// signal handler may call it.
fn not_installed(message: &[u8]) -> ! {
    write_all(b"panic: ");
    write_all(message);
    end(
        b"\nthe upward calls of the runtime library are not installed: the start program, and a \
          test that needs them, calls `upward::install` first\n",
    )
}

/// Writes a message, and ends the process. It only writes, so a signal handler may call it, and so may the allocator.
pub(crate) fn end(message: &[u8]) -> ! {
    write_all(message);
    // SAFETY: `_exit` ends the process at once and is safe in a signal handler.
    unsafe { libc::_exit(101) }
}

/// Writes all bytes to standard error.
fn write_all(mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: `bytes` is a valid slice, and `write` reads at most its length from it.
        let written = unsafe { libc::write(2, bytes.as_ptr().cast(), bytes.len()) };
        let Ok(written) = usize::try_from(written) else {
            return;
        };
        bytes = bytes.get(written..).unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::FromRawFd;

    use super::panic;

    // [EXP-34]
    #[test]
    fn a_panic_without_the_upward_calls_ends_the_process_with_a_message() {
        let mut files = [0; 2];
        // SAFETY: `files` has room for the two descriptors that `pipe` writes.
        assert_eq!(unsafe { libc::pipe(files.as_mut_ptr()) }, 0);
        let [reading, writing] = files;
        // SAFETY: the child only redirects standard error and calls `panic`, which writes and
        // ends the process with `_exit`; it touches no lock that another thread may hold.
        let child = unsafe { libc::fork() };
        if child == 0 {
            // SAFETY: both descriptors are open; standard error becomes the end of the pipe.
            unsafe { libc::dup2(writing, 2) };
            panic("it broke");
        }
        // SAFETY: the parent no longer writes to the pipe.
        unsafe { libc::close(writing) };
        // SAFETY: `reading` is open and nothing else owns it.
        let mut pipe = unsafe { File::from_raw_fd(reading) };
        let mut written = String::new();
        pipe.read_to_string(&mut written).unwrap();
        let mut status = 0;
        // SAFETY: `status` is valid for `waitpid` to write.
        unsafe { libc::waitpid(child, &raw mut status, 0) };
        assert!(libc::WIFEXITED(status));
        assert_eq!(libc::WEXITSTATUS(status), 101);
        assert!(written.starts_with("panic: it broke\n"));
        assert!(written.contains("upward calls of the runtime library are not installed"));
    }
}
