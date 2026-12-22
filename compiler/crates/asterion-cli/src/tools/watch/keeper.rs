//! Ends the program that an `asterion` started when that `asterion` is gone, however it ended: the
//! service of `asterion dev` (PKG-30), and what `--watch` runs (CMD-02).
//!
//! It cannot do that itself after a signal that it cannot catch, or a crash. So it starts
//! `asterion` again with the hidden command `COMMAND`, which starts the program and holds the
//! other end of a pipe. The system closes the pipe when the first `asterion` ends.

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::{Child, Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

use clap::{Arg, ArgMatches, Command as Arguments, value_parser};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process};

use crate::build::native;

/// The name of the hidden command.
pub(crate) const COMMAND: &str = "keep-while-open";

/// How often the program is looked at.
const LOOK: Duration = Duration::from_millis(20);
const LOOK_OF_POLL: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 20_000_000,
};

/// How many looks the program may take to end after `SIGTERM`: five seconds.
const PATIENCE: u32 = 250;

/// What `Kept` starts a program with. It is not for people.
pub(crate) fn command() -> Arguments {
    Arguments::new(COMMAND).hide(true).arg(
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
    let Some((name, arguments)) = program.split_first() else {
        return Ok(ExitCode::FAILURE);
    };
    let mut command = Command::new(name);
    command.args(arguments).stdin(Stdio::null());
    let started = native::with_this(&mut command).spawn();
    let mut kept = match started {
        Ok(kept) => kept,
        Err(error) => {
            writeln!(err, "cannot start {}: {error}", name.display())?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let pipe = io::stdin();
    loop {
        if let Some(status) = kept.try_wait()? {
            let code = status.code().and_then(|code| u8::try_from(code).ok());
            return Ok(code.map_or(ExitCode::FAILURE, ExitCode::from));
        }
        // Nothing is written into the pipe, so there is only its end to hear.
        let mut heard = [PollFd::new(&pipe, PollFlags::IN)];
        match poll(&mut heard, Some(&LOOK_OF_POLL)) {
            Ok(0) | Err(Errno::INTR) => {}
            Ok(_) | Err(_) => return end(&mut kept),
        }
    }
}

/// Asks the program to end, and ends it if it does not.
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
        thread::sleep(LOOK);
    }
    kept.kill()?;
    kept.wait()?;
    Ok(ExitCode::SUCCESS)
}
