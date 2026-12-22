//! Source files as text, and messages about them.

use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;

use clap::ArgMatches;

use asterion_diag::{Diagnostic, Diagnostics, Location, Report};
use asterion_render::{Color, Sources};
use asterion_span::{FileId, SourceFiles, Span, TextRange, TextSize};
use asterion_spec::SpecRule;

use crate::disk;

/// Reads the file at `path`. If that does not work, says why and returns nothing.
pub(crate) fn read(path: &Path, err: &mut impl Write) -> io::Result<Option<String>> {
    match disk::read(path).map(String::from_utf8) {
        Ok(Ok(text)) => Ok(Some(text)),
        Ok(Err(error)) => {
            let valid = error.utf8_error().valid_up_to();
            let text = String::from_utf8_lossy(error.as_bytes());
            show(path, &text, err, |file| vec![not_utf8(file, valid)])?;
            Ok(None)
        }
        Err(error) => {
            writeln!(err, "{}: {error}", path.display())?;
            Ok(None)
        }
    }
}

/// Shows errors about the file at `path`.
pub(crate) fn show(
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
    show_all(diagnostics.iter(), &sources, err)
}

/// Shows diagnostics.
pub(crate) fn show_all<'a>(
    diagnostics: impl Iterator<Item = &'a Diagnostic>,
    sources: &Sources<'_>,
    err: &mut impl Write,
) -> io::Result<()> {
    let color = color(&io::stderr());
    let mut shown = String::new();
    for diagnostic in diagnostics {
        asterion_render::to_terminal(&mut shown, diagnostic, sources, color)
            .map_err(io::Error::other)?;
        shown.push('\n');
    }
    err.write_all(shown.as_bytes())
}

/// The variable that tells the program that runs the tests to use colors, if it should (ARC-22).
pub(crate) fn color_variable() -> Option<&'static str> {
    let color = color(&io::stdout());
    (color == Color::Ansi).then_some("ASTERION_COLORS")
}

/// Whether messages have colors: as `--color` says, and with `auto`, only if `output` is a terminal
/// and without `NO_COLOR`. Every command accepts `--color`, and only messages and the results of
/// tests read it, so it is read here from the command line again instead of being passed through
/// every command.
fn color(output: &impl IsTerminal) -> Color {
    let matches = crate::command().try_get_matches_from(disk::arguments());
    let chosen = matches.ok().and_then(|matches| chosen(&matches));
    match chosen.as_deref() {
        Some("always") => Color::Ansi,
        Some("never") => Color::Plain,
        Some(_) | None if output.is_terminal() && !disk::wants_no_color() => Color::Ansi,
        Some(_) | None => Color::Plain,
    }
}

/// The value of `--color`, also after the name of a command.
fn chosen(matches: &ArgMatches) -> Option<String> {
    if let Some((_, arguments)) = matches.subcommand() {
        return chosen(arguments);
    }
    matches.get_one::<String>("color").cloned()
}

/// The text is only valid up to `offset`.
fn not_utf8(file: FileId, offset: usize) -> Report {
    let start = TextSize::try_from(offset).unwrap_or_default();
    let range = TextRange::empty(start);
    let location = Location::Text(Span { file, range });
    Report::new(SpecRule::LEX_01, location, "this file is not UTF-8 text")
}

/// Reports that a program cannot start, because it is a library (PRG-01).
pub(crate) fn no_main(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let place = if disk::is_file(path) {
        ""
    } else {
        " in `main.ast`"
    };
    let path = path.display();
    writeln!(err, "{path}: a program needs a function `main`{place}")?;
    Ok(ExitCode::FAILURE)
}
