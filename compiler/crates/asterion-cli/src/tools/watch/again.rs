//! `--watch` of `asterion check`, `run`, and `test` (CMD-02).
//!
//! The command itself runs in another process, which this one starts again. So every run is the
//! same as one without `--watch`, and a program that does not end can be ended.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches};

use crate::packages::workspace;
use crate::tools::check;
use crate::tools::watch::passed::Passed;
use crate::tools::watch::{Directly, Kept, Watched};
use crate::{command_line, disk, program, text};

/// How often the files are compared.
const LOOK: Duration = Duration::from_millis(100);

/// The option, as it is written.
const FLAG: &str = "--watch";

/// The argument `--watch`.
pub(crate) fn flag() -> Arg {
    Arg::new("watch")
        .long("watch")
        .action(ArgAction::SetTrue)
        .help("Goes on, and does it again after each change of a file")
}

/// What a command does again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    /// It runs a program, which can go on without an end.
    Program,
    /// It shows something, and ends.
    Problems,
    /// The same, for tests, of which only those run again that can have another result.
    Tests,
}

/// A command with `--watch`.
pub(crate) struct Watching {
    what: What,
    path: PathBuf,
}

impl Watching {
    /// The command that the arguments name, if it has `--watch`.
    pub(crate) fn asked(matches: &ArgMatches) -> Option<Self> {
        let (name, arguments) = matches.subcommand()?;
        let what = match name {
            "check" => What::Problems,
            "run" => What::Program,
            "test" => What::Tests,
            _ => return None,
        };
        let path = command_line::program_path(arguments);
        let package = (what == What::Problems).then(|| check::package_around(path));
        arguments.get_flag("watch").then(|| Self {
            what,
            path: package.flatten().unwrap_or_else(|| path.to_owned()),
        })
    }

    /// Does the command again and again without `--watch`: now, and after each change of its
    /// packages. Ends only with an error, or with the process.
    pub(crate) fn run(&self, err: &mut impl Write) -> io::Result<ExitCode> {
        if self.path == Path::new(program::INPUT) {
            writeln!(
                err,
                "the standard input is no file that can change: leave out `{FLAG}`"
            )?;
            return Ok(ExitCode::from(2));
        }
        let programs = match workspace::programs(&self.path) {
            Ok(programs) => programs,
            Err(error) => {
                writeln!(err, "{error}")?;
                return Ok(ExitCode::FAILURE);
            }
        };
        let mut watched = Watched::new(programs, Directly::Left);
        let mut passed = (self.what == What::Tests).then(Passed::new).flatten();
        loop {
            let changed = one_run(self.what, &mut watched, passed.as_mut(), err)?;
            watched.find_packages();
            text::clear_screen()?;
            writeln!(err, "changed: {}", named(&changed))?;
        }
    }
}

/// Runs the command once, and waits for a change, which ends it. Gives the files that changed.
fn one_run(
    what: What,
    watched: &mut Watched,
    mut passed: Option<&mut Passed>,
    err: &mut impl Write,
) -> io::Result<Vec<PathBuf>> {
    let mut command = Kept::command(disk::self_path()?.as_os_str())?;
    command.args(arguments());
    if let Some(passed) = &passed {
        command.env(Passed::VARIABLE, passed.path());
    }
    let mut kept = Kept::start(command)?;
    let mut has_ended = false;
    let changed = loop {
        if let Some(status) = kept.ended()?.filter(|_| !has_ended) {
            has_ended = true;
            if let Some(passed) = passed.as_mut().filter(|_| status.success()) {
                passed.keep()?;
            }
            if what == What::Program {
                let code = status.code().unwrap_or(1);
                write!(err, "ended with the exit code {code}; ")?;
            }
            writeln!(err, "waiting for a change, until Ctrl-C")?;
        }
        if let Some(changed) = watched.settled() {
            break changed;
        }
        thread::sleep(LOOK);
    };
    kept.stop()?;
    // After a run that passed, this changes nothing.
    if let Some(passed) = passed {
        passed.forget()?;
    }
    Ok(changed)
}

/// The arguments of this process without `--watch`. Something after it that looks the same is for
/// the program.
fn arguments() -> Vec<OsString> {
    let mut arguments: Vec<_> = disk::arguments().skip(1).collect();
    if let Some(at) = arguments.iter().position(|argument| argument == FLAG) {
        arguments.remove(at);
    }
    arguments
}

/// Such as `src/cart.ast and 2 more`.
fn named(files: &[PathBuf]) -> String {
    match files {
        [] => String::new(),
        [only] => only.display().to_string(),
        [first, others @ ..] => format!("{} and {} more", first.display(), others.len()),
    }
}
