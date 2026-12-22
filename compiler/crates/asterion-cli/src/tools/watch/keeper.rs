//! Ends the program that an `asterion` started when that `asterion` is gone, however it ended: what
//! `asterion dev` runs (CMD-08, PKG-30), and what `--watch` runs (CMD-02).
//!
//! It cannot do that itself after a signal that it cannot catch, or a crash. So it starts
//! `asterion` again with the hidden command `COMMAND`, which starts the program and holds the
//! other end of a pipe. The system closes the pipe when the first `asterion` ends.

use std::ffi::OsString;
use std::io::{self, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::thread;
use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches, Command as Arguments, value_parser};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process};

use crate::build::native;
use crate::disk;

/// The name of the hidden command.
pub(crate) const COMMAND: &str = "keep-while-open";

/// The options of the command, for its arguments and for `Kept`.
pub(super) const GROUP: &str = "group";
pub(super) const NAME: &str = "name";
pub(super) const REMOVE: &str = "remove";

/// How often the program is looked at while it runs.
const LOOK: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 20_000_000,
};

/// How often it is looked at after `SIGTERM`, and how many times it may be there still: for five
/// seconds.
const LOOK_AT_END: Duration = Duration::from_millis(5);
const PATIENCE: u32 = 1000;

/// What a shell adds to the number of the signal that ended a program, for its exit code.
const BY_SIGNAL: i32 = 128;

/// The exit code if the program did not end when it was asked to: the one of `SIGKILL`.
pub(super) const FORCED: u8 = 137;

/// What `Kept` starts a program with. It is not for people.
pub(crate) fn command() -> Arguments {
    Arguments::new(COMMAND)
        .hide(true)
        .arg(
            // The process group of the terminal, for a program that reads the keyboard.
            Arg::new(GROUP).long(GROUP).value_parser(value_parser!(i32)),
        )
        .arg(
            // What lists of processes call the program.
            Arg::new(NAME).long(NAME),
        )
        .arg(
            // The program is a temporary file, which nothing needs once it runs.
            Arg::new(REMOVE).long(REMOVE).action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("program")
                .num_args(1..)
                .trailing_var_arg(true)
                .allow_hyphen_values(true)
                .value_parser(value_parser!(OsString)),
        )
}

/// Runs the program that `arguments` name until it ends or the standard input is
/// closed.
pub(crate) fn keep(arguments: &ArgMatches, err: &mut impl Write) -> io::Result<ExitCode> {
    let program = arguments.get_many::<OsString>("program");
    let program: Vec<_> = program.into_iter().flatten().collect();
    let Some((path, passed)) = program.split_first() else {
        return Ok(ExitCode::FAILURE);
    };
    let mut command = Command::new(path);
    command.args(passed).stdin(Stdio::null());
    if let Some(name) = arguments.get_one::<String>(NAME) {
        command.arg0(name);
    }
    if let Some(group) = arguments.get_one::<i32>(GROUP) {
        command.stdin(disk::terminal()?).process_group(*group);
    }
    let started = native::with_this(&mut command).spawn();
    if arguments.get_flag(REMOVE) {
        disk::remove(Path::new(path))?;
    }
    let mut kept = match started {
        Ok(kept) => kept,
        Err(error) => {
            let name = PathBuf::from(path);
            writeln!(err, "cannot start {}: {error}", name.display())?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let pipe = io::stdin();
    loop {
        if let Some(status) = kept.try_wait()? {
            return Ok(code_of(status));
        }
        // Nothing is written into the pipe, so there is only its end to hear.
        let mut heard = [PollFd::new(&pipe, PollFlags::IN)];
        match poll(&mut heard, Some(&LOOK)) {
            Ok(0) | Err(Errno::INTR) => {}
            Ok(_) | Err(_) => return end(&mut kept),
        }
    }
}

/// The exit code for how the program ended, as a shell gives it.
fn code_of(status: ExitStatus) -> ExitCode {
    let of_signal = || {
        status
            .signal()
            .map(|signal| BY_SIGNAL.saturating_add(signal))
    };
    let code = status.code().or_else(of_signal);
    let code = code.and_then(|code| u8::try_from(code).ok());
    code.map_or(ExitCode::FAILURE, ExitCode::from)
}

/// Asks the program to end, and ends it if it does not, which gives `FORCED`.
fn end(kept: &mut Child) -> io::Result<ExitCode> {
    let id = i32::try_from(kept.id()).ok().and_then(Pid::from_raw);
    if let Some(id) = id {
        // It can have ended by itself a moment ago.
        let _was_there = kill_process(id, Signal::TERM);
    }
    for _ in 0..PATIENCE {
        if kept.try_wait()?.is_some() {
            return Ok(ExitCode::SUCCESS);
        }
        thread::sleep(LOOK_AT_END);
    }
    kept.kill()?;
    kept.wait()?;
    Ok(ExitCode::from(FORCED))
}
