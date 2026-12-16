//! `asterion fmt`

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_fmt::FormatError;
use asterion_render::{Color, Sources};
use asterion_span::{FileId, SourceFiles, Span, TextRange, TextSize};
use asterion_spec::SpecRule;

use crate::disk;

/// What to do with files that are not formatted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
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

/// Formats all files at `paths`. Problems with one file do not stop the others.
pub(crate) fn run<'a>(
    paths: impl Iterator<Item = &'a PathBuf>,
    mode: Mode,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let mut outcomes = Vec::new();
    for path in paths {
        match disk::source_files(path) {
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

fn format_file(path: &Path, mode: Mode, err: &mut impl Write) -> io::Result<Outcome> {
    let text = match disk::read(path).map(String::from_utf8) {
        Ok(Ok(text)) => text,
        Ok(Err(error)) => {
            let valid = error.utf8_error().valid_up_to();
            let text = String::from_utf8_lossy(error.as_bytes());
            report(path, &text, err, |file| vec![not_utf8(file, valid)])?;
            return Ok(Outcome::Failed);
        }
        Err(error) => {
            writeln!(err, "{}: {error}", path.display())?;
            return Ok(Outcome::Failed);
        }
    };
    match asterion_fmt::format(&text) {
        Ok(formatted) if formatted == text => Ok(Outcome::Unchanged),
        Ok(formatted) => {
            if mode == Mode::Check {
                writeln!(err, "{}", path.display())?;
            } else if let Err(error) = disk::replace(path, &formatted) {
                writeln!(err, "{}: {error}", path.display())?;
                return Ok(Outcome::Failed);
            }
            Ok(Outcome::Changed)
        }
        Err(FormatError::Syntax(errors)) => {
            report(path, &text, err, |file| {
                errors.iter().map(|error| error.report(file)).collect()
            })?;
            Ok(Outcome::Failed)
        }
        Err(FormatError::WouldChangeCode) => {
            let message = "formatting would change this file's meaning, so it was left alone. \
                           This is a bug in Asterion";
            writeln!(err, "{}: {message}", path.display())?;
            Ok(Outcome::Failed)
        }
    }
}

/// Shows errors about the file at `path`.
fn report(
    path: &Path,
    text: &str,
    err: &mut impl Write,
    reports: impl FnOnce(FileId) -> Vec<Report>,
) -> io::Result<()> {
    let mut files = SourceFiles::default();
    let file = files.add(path.to_string_lossy(), text);
    let mut diagnostics = Diagnostics::default();
    for report in reports(file) {
        diagnostics.error(report);
    }
    let sources = Sources {
        files: &files,
        find_node: &|_| None,
    };
    let color = if io::stderr().is_terminal() {
        Color::Ansi
    } else {
        Color::Plain
    };
    let mut shown = String::new();
    for diagnostic in diagnostics.iter() {
        asterion_render::to_terminal(&mut shown, diagnostic, &sources, color)
            .map_err(io::Error::other)?;
        shown.push('\n');
    }
    err.write_all(shown.as_bytes())
}

/// The text is only valid up to `offset`.
fn not_utf8(file: FileId, offset: usize) -> Report {
    let start = TextSize::try_from(offset).unwrap_or_default();
    let range = TextRange::empty(start);
    let location = Location::Text(Span { file, range });
    Report::new(SpecRule::LEX_01, location, "this file is not UTF-8 text")
}
