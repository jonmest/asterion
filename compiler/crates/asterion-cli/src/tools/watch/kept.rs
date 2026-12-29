//! A program that is ended when it is no longer wanted, and when this `asterion` ends.

use std::ffi::OsStr;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};

use rustix::process::Pid;

use crate::disk;
use crate::tools::watch::keeper::{self, GROUP, NAME, REMOVE};
use crate::tools::watch::loaded::Loaded;

/// What lists of processes call an `asterion` that this one started.
const SELF: &str = "asterion";

/// A program that runs, with `asterion` and the command of `keeper` as its parent.
pub(crate) struct Kept {
    keeper: Child,
}

/// How a program ended that was asked to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stopped {
    /// By itself.
    InTime,
    /// By force, because it did not end for five seconds.
    ByForce,
}

impl Kept {
    /// A command that starts this `asterion` once more with a keeper. The caller adds the arguments.
    pub(crate) fn asterion() -> io::Result<Command> {
        let mut command = keeper()?;
        // The keeper is this `asterion` too, so the path means the same file for it.
        command
            .arg(format!("--{NAME}={SELF}"))
            .arg(disk::self_path()?);
        Ok(command)
    }

    /// A command that starts `program` with a keeper. The caller adds the arguments. If the
    /// process group of the terminal is given, the program joins it and reads the keyboard, and
    /// Ctrl-C reaches it too. Otherwise it has no input.
    pub(super) fn command(program: &Loaded, group: Option<Pid>) -> io::Result<Command> {
        let mut command = keeper()?;
        let option = |name: &str, value: &str| format!("--{name}={value}");
        command.arg(option(NAME, program.name()));
        if let Some(group) = group {
            command.arg(option(GROUP, &group.as_raw_nonzero().to_string()));
        }
        if program.is_temporary() {
            command.arg(format!("--{REMOVE}"));
        }
        command.args([OsStr::new("--"), program.path().as_os_str()]);
        Ok(command)
    }

    /// Starts what `command` made.
    pub(crate) fn start(mut command: Command) -> io::Result<Self> {
        let keeper = command.spawn()?;
        Ok(Self { keeper })
    }

    /// How the program ended, if it did.
    pub(crate) fn ended(&mut self) -> io::Result<Option<ExitStatus>> {
        self.keeper.try_wait()
    }

    /// Ends the program, and waits until it is gone.
    pub(crate) fn stop(mut self) -> io::Result<Stopped> {
        if self.ended()?.is_some() {
            return Ok(Stopped::InTime);
        }
        // Closing the pipe is what tells the keeper.
        drop(self.keeper.stdin.take());
        let status = self.keeper.wait()?;
        let is_forced = status.code() == Some(i32::from(keeper::FORCED));
        Ok(if is_forced {
            Stopped::ByForce
        } else {
            Stopped::InTime
        })
    }
}

/// A command that starts the keeper, without what it keeps.
fn keeper() -> io::Result<Command> {
    let mut command = Command::new(disk::self_path()?);
    command
        .arg0(SELF)
        .arg(keeper::COMMAND)
        .stdin(Stdio::piped())
        // Ctrl-C is not for the keeper, which has to be there until the program is gone.
        .process_group(0);
    Ok(command)
}
