//! Source files as text, and messages about them.

use std::error::Error;
use std::fmt;
use std::io::{self, IsTerminal, StderrLock, StdoutLock, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::Duration;

use clap::ArgMatches;

use asterion_compile::Compilation;
use asterion_diag::{Diagnostic, Diagnostics, Location, Report};
use asterion_render::{Color, Sources, visible};
use asterion_span::{FileId, SourceFiles, Span, TextRange, TextSize};
use asterion_spec::SpecRule;

use crate::build::Aim;
use crate::packages::manifest;
use crate::{command_line, disk, program};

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

/// Reads the standard input. If it is not text, says so and returns nothing.
pub(crate) fn read_input(err: &mut impl Write) -> io::Result<Option<String>> {
    match io::read_to_string(io::stdin().lock()) {
        Ok(text) => Ok(Some(text)),
        Err(error) => {
            writeln!(err, "standard input: {error}")?;
            Ok(None)
        }
    }
}

/// An error about the file at `path` as text, for a message that is written later.
pub(crate) fn shown(path: &Path, text: &str, report: impl FnOnce(FileId) -> Report) -> String {
    let mut shown = Vec::new();
    // Writing into the memory does not fail.
    show(path, text, &mut shown, |file| vec![report(file)]).ok();
    String::from_utf8_lossy(&shown).trim_end().to_owned()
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

/// The standard error, for messages.
pub(crate) fn errors() -> Shown<StderrLock<'static>> {
    Shown(io::stderr().lock())
}

/// The standard output, for what a command says.
pub(crate) fn output() -> Shown<Output> {
    Shown(Output(io::stdout().lock()))
}

/// The standard output, whose reader can be gone.
pub(crate) struct Output(StdoutLock<'static>);

/// Nobody reads the standard output any more, as after `head` has its lines.
#[derive(Debug)]
struct NobodyReads;

impl fmt::Display for NobodyReads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the standard output was closed before everything was written")
    }
}

impl Error for NobodyReads {}

/// Whether `error` is only that whoever read the output wants no more.
pub(crate) fn nobody_reads(error: &io::Error) -> bool {
    let inner = error.get_ref();
    let gone = inner.and_then(|inner| inner.downcast_ref::<NobodyReads>());
    gone.is_some()
}

impl Output {
    fn told(error: io::Error) -> io::Error {
        if error.kind() == io::ErrorKind::BrokenPipe {
            io::Error::new(io::ErrorKind::BrokenPipe, NobodyReads)
        } else {
            error
        }
    }
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes).map_err(Self::told)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush().map_err(Self::told)
    }
}

/// Clears the terminal, if the standard output is one, for what `--watch` shows next.
pub(crate) fn clear_screen() -> io::Result<()> {
    let mut output = io::stdout();
    if output.is_terminal() {
        output.write_all(b"\x1b[2J\x1b[H")?;
        output.flush()?;
    }
    Ok(())
}

/// How long something took, such as `0.29 s`.
pub(crate) fn seconds(took: Duration) -> String {
    format!("{:.2} s", took.as_secs_f64())
}

/// Where the text of `asterion` goes. Names, paths, and what Git says can come from a stranger, so
/// what would change the terminal is written as code (ARC-22), except for the colors of messages.
pub(crate) struct Shown<W>(W);

impl<W: Write> Write for Shown<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(bytes);
        let mut rest = &*text;
        while !rest.is_empty() {
            let color = asterion_render::starts_with_color(rest).unwrap_or(0);
            let (color, after) = rest.split_at(color);
            self.0.write_all(color.as_bytes())?;
            // Up to the next color. An `ESC` that starts none is the first character here.
            let next = after.match_indices('\u{1b}').map(|(at, _)| at);
            let next = next.filter(|at| *at > 0).min().unwrap_or(after.len());
            let (plain, after) = after.split_at(next);
            self.0.write_all(visible(plain).as_bytes())?;
            rest = after;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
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

/// What `--color` asks for, read from the command line once because it cannot change in a process.
#[derive(Clone, Copy)]
enum Asked {
    Auto,
    Always,
    Never,
}

/// Whether messages have colors: as `--color` says, and with `auto`, only if `output` is a terminal
/// and without `NO_COLOR`. Every command accepts `--color`, and only messages and the results of
/// tests read it, so it is read here from the command line again instead of being passed through
/// every command.
pub(crate) fn color(output: &impl IsTerminal) -> Color {
    static NO_COLOR: OnceLock<bool> = OnceLock::new();
    let no_color = *NO_COLOR.get_or_init(disk::wants_no_color);
    color_for(asked(), output.is_terminal(), no_color)
}

/// What `--color` on the command line says, parsed once.
fn asked() -> Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let matches = command_line::command().try_get_matches_from(disk::arguments());
        let chosen = matches.ok().and_then(|matches| chosen(&matches));
        match chosen.as_deref() {
            Some("always") => Asked::Always,
            Some("never") => Asked::Never,
            Some(_) | None => Asked::Auto,
        }
    })
}

/// Whether messages have colors, when `--color` says `asked`, `is_terminal` says whether the stream
/// is a terminal, and `no_color` says whether `NO_COLOR` is set.
fn color_for(asked: Asked, is_terminal: bool, no_color: bool) -> Color {
    match asked {
        Asked::Always => Color::Ansi,
        Asked::Never => Color::Plain,
        Asked::Auto if is_terminal && !no_color => Color::Ansi,
        Asked::Auto => Color::Plain,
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

/// What a program can do to the outside world: the effects of the system that its `main` has, which
/// its signature may not say (PRG-78).
pub(crate) fn uses(compilation: &Compilation) -> String {
    let effects = &compilation.effects;
    if effects.is_empty() {
        "the program uses no system effects".to_owned()
    } else {
        format!("the program uses {}", effects.join(", "))
    }
}

/// The most places of unfinished code that a message names.
const UNFINISHED: usize = 5;

/// Which parts of the work on a program are still in it: the uses of `echo` and `todo` (PRG-77).
pub(crate) fn unfinished(compilation: &Compilation) -> Option<String> {
    let found = &compilation.unfinished;
    let shown = found.iter().take(UNFINISHED);
    let mut shown: Vec<String> = shown
        .map(|used| format!("`{}` at {}", used.name, used.place))
        .collect();
    let left = found.len().saturating_sub(UNFINISHED);
    if left > 0 {
        shown.push(format!("{left} more"));
    }
    let last = shown.pop()?;
    let places = if shown.is_empty() {
        last
    } else {
        format!("{} and {last}", shown.join(", "))
    };
    Some(format!(
        "the program is not finished: it uses {places}. Replace that first, or try the program \
         with `asterion run`"
    ))
}

/// Refuses a build for others of a program that is not finished, and says why (PRG-77).
pub(crate) fn refuses_unfinished(
    compilation: &Compilation,
    aim: Aim,
    err: &mut impl Write,
) -> io::Result<bool> {
    let unfinished = unfinished(compilation).filter(|_| aim == Aim::Finished);
    let Some(unfinished) = unfinished else {
        return Ok(false);
    };
    writeln!(err, "error: {unfinished}")?;
    Ok(true)
}

/// Reports that a program cannot start, because it is a library (PRG-01).
pub(crate) fn no_main(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    if path == Path::new(program::INPUT) {
        let message = "there is nothing to run: write some lines of code, or a function `main`";
        writeln!(err, "standard input: {message}")?;
        return Ok(ExitCode::FAILURE);
    }
    let place = if disk::is_file(path) {
        ""
    } else {
        " in `main.ast`"
    };
    let new = no_package(path);
    let path = path.display();
    writeln!(err, "{path}: a program needs a function `main`{place}{new}")?;
    Ok(ExitCode::FAILURE)
}

/// What to do in a folder that no package is in or around, for the end of a message (PKG-32).
pub(crate) fn no_package(path: &Path) -> &'static str {
    if disk::is_folder(path) && !disk::is_file(&path.join(manifest::FILE)) {
        ", and there is no `asterion.toml` here or above: `asterion new` makes a package"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use asterion_render::Color;

    use super::{Asked, Shown, color_for, shell_word};

    // [ARC-22]
    #[test]
    fn only_the_colors_of_messages_reach_the_terminal() {
        let shown = |text: &str| {
            let mut written = Vec::new();
            write!(Shown(&mut written), "{text}").unwrap();
            String::from_utf8(written).unwrap()
        };
        let message = "\u{1b}[1;31merror\u{1b}[0m: å\n";
        assert_eq!(shown(message), message);
        assert_eq!(
            shown("\u{1b}]0;x\u{7}\u{1b}[2J\u{1b}[1;34m\u{1b}\u{9b}"),
            "\\u{1b}]0;x\\u{7}\\u{1b}[2J\u{1b}[1;34m\\u{1b}\\u{9b}"
        );
    }

    // [ARC-22]
    #[test]
    fn colors_follow_the_choice_the_terminal_and_no_color() {
        assert_eq!(color_for(Asked::Always, false, true), Color::Ansi);
        assert_eq!(color_for(Asked::Never, true, false), Color::Plain);
        assert_eq!(color_for(Asked::Auto, true, false), Color::Ansi);
        assert_eq!(color_for(Asked::Auto, false, false), Color::Plain);
        assert_eq!(color_for(Asked::Auto, true, true), Color::Plain);
    }

    // [PKG-31]
    #[test]
    fn a_word_of_a_command_means_only_itself() {
        assert_eq!(shell_word("dist/shop.tar"), "dist/shop.tar");
        assert_eq!(shell_word("my shop/$(id)"), "'my shop/$(id)'");
        assert_eq!(shell_word("it's"), "'it'\\''s'");
        assert_eq!(shell_word(""), "''");
    }
}
