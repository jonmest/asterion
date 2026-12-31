//! `asterion fmt`

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_fmt::FormatError;
use clap::ArgMatches;

use crate::{disk, text};

/// What to do with files that are not formatted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Formats them.
    Write,
    /// Lists them, and fails.
    Check,
}

/// What happened to one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Unchanged,
    Changed,
    Failed,
}

/// Formats all files at the paths that the arguments name. Problems with one file do not stop the
/// others.
pub(crate) fn run(arguments: &ArgMatches, err: &mut impl Write) -> io::Result<ExitCode> {
    let paths = arguments.get_many::<PathBuf>("paths").into_iter().flatten();
    let mode = if arguments.get_flag("check") {
        Mode::Check
    } else {
        Mode::Write
    };
    let mut outcomes = Vec::new();
    for path in paths {
        match files_at(path) {
            Ok(files) => {
                for file in files {
                    outcomes.push(format_file(&file, mode, err)?);
                }
            }
            Err(error) => {
                writeln!(err, "{}: {error}", path.display())?;
                outcomes.push(Outcome::Failed);
            }
        }
    }
    let count = |wanted| {
        outcomes
            .iter()
            .filter(|outcome| **outcome == wanted)
            .count()
    };
    let changed = count(Outcome::Changed);
    if changed > 0 {
        let verb = if mode == Mode::Check {
            "need formatting"
        } else {
            "formatted"
        };
        writeln!(err, "{changed} of {} files {verb}", outcomes.len())?;
    }
    let passed = count(Outcome::Failed) == 0 && (mode == Mode::Write || changed == 0);
    Ok(if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// The files that `path` stands for. A link in a folder is left out, because what it leads to can
/// be anywhere, and has a place of its own (PKG-10). One that the user names is followed.
fn files_at(path: &Path) -> io::Result<Vec<PathBuf>> {
    if disk::is_file(path) {
        return Ok(vec![if disk::is_link(path)? {
            disk::full_path(path)?
        } else {
            path.to_owned()
        }]);
    }
    let mut files = disk::source_files(path)?;
    files.retain(|file| !disk::is_link(file).unwrap_or(true));
    Ok(files)
}

fn format_file(path: &Path, mode: Mode, err: &mut impl Write) -> io::Result<Outcome> {
    let Some(text) = text::read(path, err)? else {
        return Ok(Outcome::Failed);
    };
    match asterion_fmt::format(&text) {
        Ok(formatted) if formatted == text => Ok(Outcome::Unchanged),
        Ok(formatted) => {
            if mode == Mode::Check {
                writeln!(err, "{}", path.display())?;
            } else if disk::is_only_for_reading(path)? {
                let message = "this file is read-only, so it was not formatted";
                writeln!(err, "{}: {message}", path.display())?;
                return Ok(Outcome::Failed);
            } else if let Err(error) = disk::replace(path, &formatted) {
                writeln!(err, "{}: {error}", path.display())?;
                return Ok(Outcome::Failed);
            }
            Ok(Outcome::Changed)
        }
        Err(FormatError::Syntax(errors)) => {
            text::show(path, &text, err, |file| {
                errors.iter().map(|error| error.report(file)).collect()
            })?;
            Ok(Outcome::Failed)
        }
        Err(FormatError::WouldChangeCode) => {
            let message = "this file was not formatted, because that would have changed what its \
                           code does. This is a bug in Asterion: please report it";
            writeln!(err, "{}: {message}", path.display())?;
            Ok(Outcome::Failed)
        }
    }
}
