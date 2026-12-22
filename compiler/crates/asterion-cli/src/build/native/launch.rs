//! Starts an executable, for `asterion run` and `asterion test`.

use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::process::{self, Command, ExitCode, ExitStatus};

use asterion_codegen_native::Machine;

use crate::disk;
use crate::run::Replace;
use crate::test::Variable;

use super::memory;

/// Whether the runtime library checks the objects: it fails if one is left alive, and stops when
/// a count changes after its object was freed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Objects {
    Checked,
    Unchecked,
}

/// How an executable runs.
#[derive(Clone, Copy)]
pub(super) struct How<'variables> {
    pub(super) objects: Objects,
    /// More environment variables.
    pub(super) variables: &'variables [Variable],
    pub(super) replace: Replace,
}

/// Runs an executable. `asterion` becomes the program if nothing has to happen after it, so a
/// signal reaches the program and no child outlives `asterion` (PRG-05). A machine that does not
/// run programs from memory gets a temporary file instead, and so does a program for another
/// machine, which runs through the program that `ASTERION_RUN_WITH` names, or by itself if the
/// system knows how to run it.
pub(super) fn start(
    bytes: &[u8],
    machine: Machine,
    arguments: &[String],
    how: How<'_>,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let is_here = Machine::here() == Some(machine);
    let in_memory = is_here.then(|| memory::executable_in_memory("asterion-native", bytes));
    if let Some((_file, path)) = in_memory.flatten() {
        let mut command = Command::new(path);
        command.arg0("asterion-native");
        ready(&mut command, arguments, how);
        if how.replace == Replace::Yes {
            // This comes back only if the system refuses the file.
            let _refused = command.exec();
        } else if let Ok(status) = with_this(&mut command).status() {
            return Ok(code_of(status));
        }
    }
    let file = disk::temporary_executable("asterion-native", bytes)?;
    let mut command = match disk::variable("ASTERION_RUN_WITH").filter(|_| !is_here) {
        Some(program) => {
            let mut command = Command::new(program);
            command.arg(&file);
            command
        }
        None => Command::new(&file),
    };
    ready(&mut command, arguments, how);
    if is_here {
        with_this(&mut command);
    }
    let status = command.status();
    disk::remove(&file)?;
    let status = match status {
        Err(error) if !is_here => {
            let machine = machine.name();
            writeln!(
                err,
                "error: this machine cannot run a program for {machine}: {error}\n  \
                 `asterion build --target {machine}` writes it to a file for a machine that can"
            )?;
            return Ok(ExitCode::FAILURE);
        }
        status => status?,
    };
    Ok(code_of(status))
}

/// Lets a native program that `asterion` waits for end when `asterion` ends, also by a signal that
/// nothing can catch (PRG-05). The start program asks the system for it.
pub(crate) fn with_this(command: &mut Command) -> &mut Command {
    command.env("ASTERION_PARENT", process::id().to_string())
}

/// Gives the program its arguments and what the runtime library reads from the environment.
fn ready(command: &mut Command, arguments: &[String], how: How<'_>) {
    command.args(arguments);
    if how.objects == Objects::Checked {
        command.env("ASTERION_CHECK_OBJECTS", "2");
    }
    command.envs(
        how.variables
            .iter()
            .map(|variable| (variable.name, &variable.value)),
    );
}

/// The exit code of a program that ended. There is none if a signal ended it.
fn code_of(status: ExitStatus) -> ExitCode {
    let code = status.code().map(u8::try_from);
    code.and_then(Result::ok)
        .map_or(ExitCode::FAILURE, ExitCode::from)
}
