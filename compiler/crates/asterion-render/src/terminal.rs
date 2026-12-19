//! Diagnostics as text.

use std::fmt::{self, Display, Write};

use asterion_diag::{Diagnostic, Location, Severity};
use asterion_span::{LineColumn, Span};

use crate::Sources;
use crate::difference;

/// Whether to use colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    /// For terminals.
    Ansi,
    /// For files and pipes.
    Plain,
}

const RED: &str = "1;31";
const YELLOW: &str = "1;33";
pub(crate) const BLUE: &str = "1;34";

impl Color {
    pub(crate) fn paint(self, code: &'static str, text: impl Display) -> String {
        match self {
            Self::Ansi => format!("\u{1b}[{code}m{text}\u{1b}[0m"),
            Self::Plain => text.to_string(),
        }
    }
}

/// A place that a diagnostic points to, and how to mark it.
struct Place<'message> {
    location: Location,
    message: &'message str,
    symbol: char,
    color: &'static str,
}

/// A marked place on one line of a file.
struct Mark<'message> {
    start: LineColumn,
    width: usize,
    symbol: char,
    color: &'static str,
    message: &'message str,
}

/// Writes a diagnostic with the code it is about.
///
/// # Errors
/// If `out` fails, which a `String` never does.
pub fn to_terminal(
    out: &mut impl Write,
    diagnostic: &Diagnostic,
    sources: &Sources<'_>,
    color: Color,
) -> fmt::Result {
    let report = diagnostic.report();
    let severity_color = match diagnostic.severity() {
        Severity::Error | Severity::InternalError => RED,
        Severity::Warning => YELLOW,
    };
    let rule = report
        .rule()
        .map_or_else(String::new, |rule| format!("[{rule}]"));
    let title = color.paint(severity_color, format!("{}{rule}", diagnostic.severity()));
    writeln!(out, "{title}: {}", report.message())?;

    let mut places = vec![Place {
        location: report.location(),
        message: "",
        symbol: '^',
        color: severity_color,
    }];
    places.extend(report.labels().iter().map(|label| Place {
        location: label.location,
        message: &label.message,
        symbol: '-',
        color: BLUE,
    }));
    write_places(out, places, sources, color)?;
    if let Some(difference) = report.compared() {
        difference::write(out, difference, color)?;
    }

    for note in report.notes() {
        writeln!(out, "  {} note: {note}", color.paint(BLUE, "="))?;
    }
    for hint in report.hints() {
        writeln!(out, "  {} help: {}", color.paint(BLUE, "="), hint.message)?;
    }
    if let Some(rule) = report.rule() {
        writeln!(
            out,
            "  {} see: asterion explain {rule}",
            color.paint(BLUE, "=")
        )?;
    }
    Ok(())
}

/// Shows the marked lines, one group for each file, in the order of the first mention.
fn write_places(
    out: &mut impl Write,
    places: Vec<Place<'_>>,
    sources: &Sources<'_>,
    color: Color,
) -> fmt::Result {
    let mut groups: Vec<(Span, Vec<Mark<'_>>)> = Vec::new();
    for place in places {
        let Some(span) = sources.span(place.location) else {
            continue;
        };
        let mark = mark(&place, span, sources);
        match groups.iter_mut().find(|(first, _)| first.file == span.file) {
            Some((_, marks)) => marks.push(mark),
            None => groups.push((span, vec![mark])),
        }
    }
    for (first, marks) in groups {
        write_group(out, first, marks, sources, color)?;
    }
    Ok(())
}

fn mark<'message>(place: &Place<'message>, span: Span, sources: &Sources<'_>) -> Mark<'message> {
    let file = &sources.files[span.file];
    let start = file.line_column(span.range.start());
    let end = file.line_column(span.range.end());
    let end_column = if end.line == start.line {
        end.column
    } else {
        file.line(start.line).chars().count() + 1
    };
    Mark {
        start,
        width: end_column.saturating_sub(start.column).max(1),
        symbol: place.symbol,
        color: place.color,
        message: place.message,
    }
}

fn write_group(
    out: &mut impl Write,
    first: Span,
    mut marks: Vec<Mark<'_>>,
    sources: &Sources<'_>,
    color: Color,
) -> fmt::Result {
    let file = &sources.files[first.file];
    let LineColumn { line, column } = file.line_column(first.range.start());
    marks.sort_by_key(|mark| mark.start);
    let last_line = marks.last().map_or(line, |mark| mark.start.line);
    let margin = " ".repeat(last_line.to_string().len());
    let bar = color.paint(BLUE, "|");

    writeln!(
        out,
        "{margin}{} {}:{line}:{column}",
        color.paint(BLUE, "-->"),
        file.path()
    )?;
    writeln!(out, "{margin} {bar}")?;
    let mut previous = None;
    for mark in marks {
        let text = file.line(mark.start.line);
        if previous != Some(mark.start.line) {
            if previous.is_some_and(|line| line + 1 < mark.start.line) {
                writeln!(out, "{}", color.paint(BLUE, "..."))?;
            }
            let number = format!("{:>width$}", mark.start.line, width = margin.len());
            writeln!(out, "{} {bar} {text}", color.paint(BLUE, number))?;
            previous = Some(mark.start.line);
        }
        // Tabs are kept, so that the marker lines up however wide the terminal shows them.
        let indent: String = (text.chars().take(mark.start.column - 1))
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        let underline = mark.symbol.to_string().repeat(mark.width);
        let marker = color.paint(
            mark.color,
            format!("{underline} {}", mark.message).trim_end(),
        );
        writeln!(out, "{margin} {bar} {indent}{marker}")?;
    }
    writeln!(out, "{margin} {bar}")
}
