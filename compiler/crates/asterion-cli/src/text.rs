//! Source files as text, and messages about them.

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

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

/// `text` as one word of a command for a shell: in quotes if it has more than letters, digits, and
/// characters that no shell reads in its own way.
pub(crate) fn shell_word(text: &str) -> String {
    let is_plain = |letter: char| letter.is_alphanumeric() || "/._-:@%+=".contains(letter);
    if !text.is_empty() && text.chars().all(is_plain) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// Says which files and folders a build left out because their names start with `.`.
pub(crate) fn say_left_out(hidden: &[PathBuf], err: &mut impl Write) -> io::Result<()> {
    if hidden.is_empty() {
        return Ok(());
    }
    writeln!(err, "left out, because their names start with `.`:")?;
    for path in hidden {
        writeln!(err, "  {}", path.display())?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::shell_word;

    // [PKG-31]
    #[test]
    fn a_word_of_a_command_means_only_itself() {
        assert_eq!(shell_word("dist/shop.tar"), "dist/shop.tar");
        assert_eq!(shell_word("my shop/$(id)"), "'my shop/$(id)'");
        assert_eq!(shell_word("it's"), "'it'\\''s'");
        assert_eq!(shell_word(""), "''");
    }
}
