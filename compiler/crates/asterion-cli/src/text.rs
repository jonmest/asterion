//! Source files as text, and messages about them.

use std::io::{self, IsTerminal, Write};
use std::path::Path;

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
    let color = if io::stderr().is_terminal() {
        Color::Ansi
    } else {
        Color::Plain
    };
    let mut shown = String::new();
    for diagnostic in diagnostics {
        asterion_render::to_terminal(&mut shown, diagnostic, sources, color)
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
