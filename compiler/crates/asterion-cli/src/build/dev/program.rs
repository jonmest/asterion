//! `asterion dev` for a native program: builds and runs it, and starts it again after each change
//! (CMD-08). The program that runs goes on until the next one is ready.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use crate::build::dev::command::{DevError, Options};
use crate::build::native;
use crate::build::record::File;
use crate::build::target::{self, Target};
use crate::packages::search::targets::Purpose;
use crate::program::Session;
use crate::text;
use crate::tools::watch::{
    self, Current, Directly, Keyboard, Loaded, Moment, Start, Stopped, Watched,
};

/// What is said when nothing happens before the next change.
pub(super) const WAITS: &str = "waiting for a change, until Ctrl-C";

/// An old program that takes longer than this to end is worth a word.
const SLOW: Duration = Duration::from_secs(1);

/// The program at `path`, which is built and started again and again.
struct Program<'command> {
    path: &'command Path,
    /// What it gets each time.
    arguments: &'command [String],
    watched: Watched,
    /// The standard library, which every build uses again.
    library: Session,
    current: Current,
}

/// Builds and runs the program at `path`, now and after each change. Ends only with an error, or
/// with the process.
pub(super) fn run(path: &Path, arguments: &[String], err: &mut impl Write) -> io::Result<ExitCode> {
    let mut program = Program {
        path,
        arguments,
        watched: Watched::new(vec![path.to_owned()], Directly::Left),
        library: Session::new(),
        current: Current::new()?,
    };
    loop {
        let changed = match program.build(err)? {
            Some(changed) => changed,
            None => program.wait(err)?,
        };
        writeln!(err, "\nchanged: {}", watch::named(&changed))?;
    }
}

impl Program<'_> {
    /// Builds the program, and starts it in place of the one that runs, unless it is the same. If
    /// files changed while it was built, nothing is said or started, and this gives these files.
    fn build(&mut self, err: &mut impl Write) -> io::Result<Option<Vec<PathBuf>>> {
        let begun = Moment::now();
        // First, so that a change from now on is seen. The packages can change with `asterion.toml`.
        self.watched.find_packages();
        self.library.start_again();
        let mut messages = Vec::new();
        let made = self.executable(&mut messages);
        if let Some(changed) = self.watched.already() {
            return Ok(Some(changed));
        }
        err.write_all(&messages)?;
        self.say_end(err)?;
        let is_running = self.current.is_running();
        match made {
            Err(error) => writeln!(err, "error: {error}")?,
            Ok(Some(made)) => return self.start(made, begun.passed(), err).map(|()| None),
            Ok(None) => {}
        }
        if is_running {
            writeln!(
                err,
                "the program from before the change keeps running; {WAITS}"
            )?;
        } else {
            writeln!(err, "{WAITS}")?;
        }
        Ok(None)
    }

    /// The executable of the program as it is now, or `None` after its problems were written.
    fn executable(&self, messages: &mut Vec<u8>) -> io::Result<Option<File>> {
        match target::chosen(self.path, None, Purpose::Program, messages)? {
            Some(Target::Native(machine)) => {
                native::to_run(self.path, machine, &self.library, messages)
            }
            Some(Target::Browser) => {
                let path = self.path.display();
                writeln!(
                    messages,
                    "{path}: this is a page now: stop this `asterion dev` with Ctrl-C and start it \
                     again"
                )?;
                Ok(None)
            }
            None => Ok(None),
        }
    }

    /// Starts `made`, whose build took `took`, in place of the program that runs.
    fn start(&mut self, made: File, took: Duration, err: &mut impl Write) -> io::Result<()> {
        let took = text::seconds(took);
        if self.current.is_same(&made.content) {
            return writeln!(
                err,
                "built in {took}: nothing changed in the program, which keeps running"
            );
        }
        let is_again = self.current.is_running();
        stop(&self.current, err)?;
        let again = if is_again { ", started again" } else { "" };
        writeln!(err, "built in {took}{again}")?;
        err.flush()?;
        let start = Start {
            arguments: self.arguments,
            variables: &[],
            folder: None,
            keyboard: Keyboard::Program,
        };
        self.current
            .start(Loaded::new(made.name, made.content)?, &start)
    }

    /// Waits for a change, and gives the files that changed. Says when the program ends meanwhile.
    fn wait(&mut self, err: &mut impl Write) -> io::Result<Vec<PathBuf>> {
        loop {
            if self.say_end(err)? {
                writeln!(err, "{WAITS}")?;
            }
            if let Some(changed) = self.watched.settled() {
                return Ok(changed);
            }
            thread::sleep(self.watched.pause());
        }
    }

    /// Whether the program ended since the last look, which is said.
    fn say_end(&self, err: &mut impl Write) -> io::Result<bool> {
        let Some(code) = self.current.ended()? else {
            return Ok(false);
        };
        writeln!(err, "ended with the exit code {code}")?;
        Ok(true)
    }
}

/// Ends the program that runs, and says so if that took long.
pub(super) fn stop(current: &Current, err: &mut impl Write) -> io::Result<()> {
    let asked = Moment::now();
    let stopped = current.stop()?;
    let took = asked.passed();
    if stopped == Stopped::ByForce {
        writeln!(
            err,
            "the old program did not stop when it was asked to, so it was killed"
        )
    } else if took > SLOW {
        let took = text::seconds(took);
        writeln!(err, "the old program took {took} to stop")
    } else {
        Ok(())
    }
}

/// Whether `asterion dev` with `options` can run the native program at `path`.
pub(super) fn check(path: &Path, options: &Options<'_>) -> Result<(), DevError> {
    target::native_here().map_err(DevError::NoNative)?;
    let option = match (options.port, options.api) {
        (Some(_), _) => "--port",
        (None, Some(_)) => "--api",
        (None, None) => return Ok(()),
    };
    Err(DevError::OnlyForPage {
        path: path.to_owned(),
        option,
    })
}
