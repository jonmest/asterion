//! `--watch` of `asterion check` and `test` (CMD-02).
//!
//! The command itself runs in another process, which this one starts again. So every run is the
//! same as one without `--watch`, and a test that does not end can be ended.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;

use clap::{Arg, ArgAction, ArgMatches};

use crate::packages::workspace;
use crate::tools::check;
use crate::tools::watch::passed::Passed;
use crate::tools::watch::{self, Directly, Kept, Watched};
use crate::{command_line, disk, text};

/// The option, as it is written.
const FLAG: &str = "--watch";

/// The argument `--watch`.
pub(crate) fn flag() -> Arg {
    Arg::new("watch")
        .long("watch")
        .action(ArgAction::SetTrue)
        .help("Keeps running, and does it again after each change of a file")
}

/// What a command does again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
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
    pub(crate) fn asked(matches: &ArgMatches) -> io::Result<Option<Self>> {
        let (what, arguments) = match matches.subcommand() {
            Some(("check", arguments)) => (What::Problems, arguments),
            Some(("test", arguments)) => (What::Tests, arguments),
            Some(_) | None => return Ok(None),
        };
        if !arguments.get_flag("watch") {
            return Ok(None);
        }
        let path = command_line::package_path(arguments)?;
        let library = check::library_around(&path).filter(|_| what == What::Problems);
        Ok(Some(Self {
            what,
            path: library.unwrap_or(path),
        }))
    }

    /// Does the command again and again without `--watch`: now, and after each change of its
    /// packages. Ends only with an error, or with the process.
    pub(crate) fn run(&self, err: &mut impl Write) -> io::Result<ExitCode> {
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
            let changed = one_run(&mut watched, passed.as_mut(), err)?;
            watched.find_packages();
            text::clear_screen()?;
            writeln!(err, "changed: {}", watch::named(&changed))?;
        }
    }
}

/// Runs the command once, and waits for a change, which ends it. Gives the files that changed.
fn one_run(
    watched: &mut Watched,
    mut passed: Option<&mut Passed>,
    err: &mut impl Write,
) -> io::Result<Vec<PathBuf>> {
    let mut command = Kept::asterion()?;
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
            writeln!(err, "waiting for a change, until Ctrl-C")?;
        }
        if let Some(changed) = watched.settled() {
            break changed;
        }
        thread::sleep(watched.pause());
    };
    kept.stop()?;
    // After a run that passed, this changes nothing.
    if let Some(passed) = passed {
        passed.forget()?;
    }
    Ok(changed)
}

/// The arguments of this process without `--watch`.
fn arguments() -> Vec<OsString> {
    let mut arguments: Vec<_> = disk::arguments().skip(1).collect();
    if let Some(at) = arguments.iter().position(|argument| argument == FLAG) {
        arguments.remove(at);
    }
    arguments
}
