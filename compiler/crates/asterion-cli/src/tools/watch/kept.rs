//! A program that is ended when it is no longer wanted, and when this `asterion` ends.

use std::ffi::OsStr;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};

use crate::disk;
use crate::tools::watch::keeper;

/// A program that runs, with `asterion` and the command of `keeper` as its parent.
pub(crate) struct Kept {
    keeper: Child,
}

impl Kept {
    /// A command that starts `program` with a keeper. The caller adds its arguments.
    pub(crate) fn command(program: &OsStr) -> io::Result<Command> {
        let mut command = Command::new(disk::self_path()?);
        command
            .args([OsStr::new(keeper::COMMAND), program])
            .stdin(Stdio::piped())
            // Ctrl-C is only for this `asterion`. The program then ends as its keeper says.
            .process_group(0);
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
    pub(crate) fn stop(mut self) -> io::Result<()> {
        // Closing the pipe is what tells the keeper.
        drop(self.keeper.stdin.take());
        self.keeper.wait().map(|_| ())
    }
}
