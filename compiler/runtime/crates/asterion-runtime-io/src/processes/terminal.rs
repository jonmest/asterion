//! The terminal of this program, which another program can have while it runs (PRG-163).

use std::io;
use std::mem;
use std::ptr;

use super::child::Exit;

/// Runs in the new process before the program does: makes it a process group of its own, which gets
/// what is typed at the terminal, if the input is one.
pub(super) fn take() -> io::Result<()> {
    // SAFETY: `setpgid` with zeros changes only this process.
    if unsafe { libc::setpgid(0, 0) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `getpid` has no conditions.
    give_to(unsafe { libc::getpid() });
    Ok(())
}

/// Makes a process group the one that the terminal belongs to. Does nothing without a terminal.
fn give_to(group: libc::pid_t) {
    // A process that is not in the group of the terminal would be stopped by this signal.
    // SAFETY: an all-zero `sigset_t` is a valid value, which `sigemptyset` sets anew.
    let mut held: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: as above.
    let mut before: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: `held` is valid for writing.
    unsafe { libc::sigemptyset(&raw mut held) };
    // SAFETY: as above.
    unsafe { libc::sigaddset(&raw mut held, libc::SIGTTOU) };
    // SAFETY: both sets are valid, and only the mask of this thread changes.
    unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &raw const held, &raw mut before) };
    // SAFETY: `tcsetpgrp` has no conditions, and says so if the input is no terminal.
    unsafe { libc::tcsetpgrp(libc::STDIN_FILENO, group) };
    // SAFETY: `before` was written above.
    unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &raw const before, ptr::null_mut()) };
}

/// How the terminal was before another program got it.
pub(super) struct Modes(libc::termios);

impl Modes {
    /// Those of now, or `None` if the input is no terminal.
    pub(super) fn now() -> Option<Modes> {
        // SAFETY: an all-zero `termios` is a valid value.
        let mut modes: libc::termios = unsafe { mem::zeroed() };
        // SAFETY: `modes` is valid for writing.
        let found = unsafe { libc::tcgetattr(libc::STDIN_FILENO, &raw mut modes) };
        (found == 0).then_some(Modes(modes))
    }

    /// Gives the terminal back to this program, and its modes too if the other program was ended
    /// by a signal before it could do that itself.
    pub(super) fn give_back(&self, exit: Option<Exit>) {
        // SAFETY: `getpgrp` has no conditions.
        give_to(unsafe { libc::getpgrp() });
        if matches!(exit, Some(Exit::Signal(_))) {
            // SAFETY: `self.0` is what `tcgetattr` wrote.
            unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSADRAIN, &raw const self.0) };
        }
    }
}
