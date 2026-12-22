//! Starting a program, so that it gets nothing of this one that it should not have.

use std::io;
use std::mem;
use std::os::unix::process::CommandExt;
use std::process::{self, Child, Stdio};
use std::ptr;

use asterion_runtime_panics::console;

use super::command::{Command, Destination};
use super::problems::{self, Problem};

/// Starts a program. The system sends it `SIGTERM` when the thread that called this ends.
pub(super) fn start(command: &Command) -> Result<Child, Problem> {
    // What this program wrote before comes before what the other one writes.
    console::flush().ok();
    let mut starting = process::Command::new(&command.program);
    starting.args(&command.arguments);
    if !command.adds_variables {
        starting.env_clear();
    }
    for variable in &command.variables {
        starting.env(&variable.name, &variable.value);
    }
    if let Some(folder) = &command.folder {
        starting.current_dir(folder);
    }
    starting
        .stdin(Stdio::piped())
        .stdout(stdio(command.output))
        .stderr(stdio(command.errors));
    let parent = process::id();
    // SAFETY: `prepare` only calls functions of the system that a process may call between `fork`
    // and `exec`, and touches no memory that another thread may have been changing.
    unsafe { starting.pre_exec(move || prepare(parent)) };
    let started = starting.spawn();
    started.map_err(|error| problems::of_start(&error, command))
}

fn stdio(destination: Destination) -> Stdio {
    match destination {
        Destination::Kept => Stdio::piped(),
        Destination::Shown => Stdio::inherit(),
        Destination::Dropped => Stdio::null(),
    }
}

/// Runs in the new process before the program does.
fn prepare(parent: u32) -> io::Result<()> {
    // A session of its own is a process group as well, and has no terminal: a program that asks for
    // a password fails, where one that is only in another group would stop and never go on.
    // SAFETY: `setsid` changes only this process.
    if unsafe { libc::setsid() } < 0 {
        return Err(io::Error::last_os_error());
    }
    unblock_signals();
    // SAFETY: `prctl` with `PR_SET_PDEATHSIG` changes only what happens to this process later.
    unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) };
    // SAFETY: `getppid` has no conditions.
    if u32::try_from(unsafe { libc::getppid() }) != Ok(parent) {
        return Err(io::Error::from_raw_os_error(libc::ESRCH));
    }
    // Rust opens every file so that `exec` closes it. This does the same for those of C libraries
    // and those that this program itself was started with. A Linux before 5.11 does not know it.
    // SAFETY: `close_range` with this flag only marks files, those from 3 on.
    unsafe {
        libc::syscall(
            libc::SYS_close_range,
            3,
            libc::c_uint::MAX,
            libc::CLOSE_RANGE_CLOEXEC,
        )
    };
    Ok(())
}

/// Lets every signal through. This program blocks Ctrl-C and `SIGTERM` on all of its threads, which
/// the new process has from it.
fn unblock_signals() {
    // SAFETY: an all-zero `sigset_t` is a valid value, which `sigemptyset` sets anew.
    let mut none: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: `none` is valid for writing.
    unsafe { libc::sigemptyset(&raw mut none) };
    // SAFETY: `pthread_sigmask` changes the mask of the calling thread only.
    unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &raw const none, ptr::null_mut()) };
}
