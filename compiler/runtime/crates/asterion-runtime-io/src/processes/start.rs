//! Starting a program, so that it gets nothing of this one that it should not have.

use std::ffi::OsStr;
use std::io;
use std::mem;
use std::os::unix::process::CommandExt;
use std::process::{self, Child, Stdio};
use std::ptr;

use asterion_runtime_panics::console;

use super::command::{Command, Destination, Source, Variable, Word};
use super::problems::{self, Problem};
use super::terminal;

/// The texts of a command that the system can get, checked in the order of its fields.
struct Texts<'command> {
    program: &'command OsStr,
    arguments: Vec<&'command OsStr>,
    variables: Vec<(&'command OsStr, &'command OsStr)>,
    folder: Option<&'command OsStr>,
}

fn texts<'command>(
    program: &'command Word,
    arguments: &'command [Word],
    variables: &'command [Variable],
    folder: Option<&'command Word>,
) -> Result<Texts<'command>, Problem> {
    let program = program.os("a program")?;
    let arguments = arguments
        .iter()
        .map(|argument| argument.os("an argument"))
        .collect::<Result<Vec<_>, _>>()?;
    let mut converted = Vec::with_capacity(variables.len());
    for variable in variables {
        let name = variable.name.os("a variable")?;
        let value = variable.value.os("a variable")?;
        converted.push((name, value));
    }
    let folder = match folder {
        Some(folder) => Some(folder.os("a folder")?),
        None => None,
    };
    Ok(Texts {
        program,
        arguments,
        variables: converted,
        folder,
    })
}

/// Starts a program. The system sends it `SIGTERM` when the thread that called this ends.
pub(super) fn start(command: Command) -> Result<Child, Problem> {
    let Command {
        program,
        arguments,
        folder,
        variables,
        adds_variables,
        input,
        output,
        errors,
    } = command;
    let texts = texts(&program, &arguments, &variables, folder.as_ref())?;
    // What this program wrote before comes before what the other one writes.
    console::flush().ok();
    let mut starting = process::Command::new(texts.program);
    starting.args(texts.arguments);
    if !adds_variables {
        starting.env_clear();
    }
    for (variable, (name, value)) in variables.iter().zip(texts.variables) {
        // With `A=B` as the name, the program would get the variable `A`.
        if variable.name.cannot_name() {
            let message = format!(
                "`{}` cannot be the name of a variable",
                variable.name.written()
            );
            return Err(Problem::Other(message));
        }
        starting.env(name, value);
    }
    if let Some(folder) = texts.folder {
        starting.current_dir(folder);
    }
    starting.stdout(stdio(output)).stderr(stdio(errors));
    let session = match input {
        Source::Terminal => Session::Terminal,
        Source::Written | Source::Program(_) => Session::Own,
    };
    starting.stdin(match input {
        Source::Written => Stdio::piped(),
        Source::Terminal => Stdio::inherit(),
        Source::Program(before) => Stdio::from(before),
    });
    let parent = process::id();
    // SAFETY: `prepare` only calls functions of the system that a process may call between `fork`
    // and `exec`, and touches no memory that another thread may have been changing.
    unsafe { starting.pre_exec(move || prepare(parent, session)) };
    let started = starting.spawn();
    started.map_err(|error| problems::of_start(&error, texts.folder))
}

fn stdio(destination: Destination) -> Stdio {
    match destination {
        Destination::Kept => Stdio::piped(),
        Destination::Shown => Stdio::inherit(),
        Destination::Dropped => Stdio::null(),
        Destination::Program(next) => Stdio::from(next),
    }
}

/// Whether a program has the terminal of this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Session {
    Terminal,
    /// It has a session of its own, and none.
    Own,
}

/// Runs in the new process before the program does.
fn prepare(parent: u32, session: Session) -> io::Result<()> {
    if session == Session::Terminal {
        terminal::take()?;
    // A session of its own is a process group as well, and has no terminal: a program that asks for
    // a password fails, where one that is only in another group would stop and never go on.
    // SAFETY: `setsid` changes only this process.
    } else if unsafe { libc::setsid() } < 0 {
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
