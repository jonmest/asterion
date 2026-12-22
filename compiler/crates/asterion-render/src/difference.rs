//! What is needed and what there is, under each other, with the parts that differ marked (ARC-22).
//!
//! A short difference is two lines, aligned so that equal parts stand in the same columns:
//!
//! ```text
//!   = expected: fn(Model, Msg) -> (Model, Cmd[Msg])
//!   = actual:   fn(Model, Msg) -> (Model, Cmd[Msg], _)
//!   =                                             +++
//! ```
//!
//! `^` marks a part that is different on both sides, `+` one that only the actual side has, and
//! `-` one that only the expected side has, under the gap that it leaves in the actual line. A long
//! one has a line for each item of a list, and shows the lines that differ as a diff does, with
//! `-` for what is needed and `+` for what there is. Colors add to the marks and never replace them.

use std::fmt::{self, Write};
use std::iter;

use asterion_diag::{Difference, Part, Side};

use crate::layout::{self, Line, Mark, Piece};
use crate::terminal::{BLUE, Color};

/// The columns that a line of a type may take, so that a message fits in 100.
const LIMIT: usize = 84;

/// The colors of what is needed and of what there is: blue and orange, which people who cannot tell
/// red from green see as different, and which can be read on a dark and on a light background.
pub(crate) const EXPECTED: &str = "38;5;33";
pub(crate) const ACTUAL: &str = "38;5;166";

/// Text with colors, and its width without them.
#[derive(Default)]
struct Row {
    text: String,
    width: usize,
}

impl Row {
    fn push(&mut self, text: &str, paint: Option<&'static str>, color: Color) {
        if text.is_empty() {
            return;
        }
        match paint {
            Some(code) => self.text.push_str(&color.paint(code, text)),
            None => self.text.push_str(text),
        }
        self.width += layout::width(text);
    }

    fn pad(&mut self, columns: usize) {
        self.text.extend(iter::repeat_n(' ', columns));
        self.width += columns;
    }

    fn pad_to(&mut self, column: usize) {
        self.pad(column.saturating_sub(self.width));
    }
}

/// One line of both sides, and the marks under it.
#[derive(Default)]
struct Aligned {
    expected: Row,
    actual: Row,
    marks: Row,
}

/// Writes the two sides of `difference` under the notes of a message.
pub(crate) fn write(out: &mut impl Write, difference: &Difference, color: Color) -> fmt::Result {
    let lines = layout::lines(&difference.parts, LIMIT);
    let is_marked = !matches!(difference.parts, Part::Changed { .. });
    let name = match &difference.expected_name {
        Some(name) => format!(" (`{name}`)"),
        None => String::new(),
    };
    let bar = color.paint(BLUE, "=");
    if let [line] = &lines[..] {
        let aligned = align(line, color);
        let expected = format!("expected{name}:");
        let label = layout::width(&expected).max(7) + 1;
        writeln!(out, "  {bar} {expected:<label$}{}", aligned.expected.text)?;
        writeln!(out, "  {bar} {:<label$}{}", "actual:", aligned.actual.text)?;
        if is_marked && aligned.marks.width > 0 {
            let marks = aligned.marks.text.trim_end();
            writeln!(out, "  {bar} {:label$}{marks}", "")?;
        }
        return Ok(());
    }
    writeln!(out, "  {bar} expected{name} (-) and actual (+):")?;
    let mut is_left_out = false;
    for (at, line) in lines.iter().enumerate() {
        if is_far(&lines, at) {
            if !is_left_out {
                writeln!(out, "  {bar}     {}...", " ".repeat(line.indent))?;
            }
            is_left_out = true;
            continue;
        }
        is_left_out = false;
        write_line(out, line, color)?;
    }
    Ok(())
}

/// Whether the line at `at` is one of several that are the same on both sides, and so is each line
/// next to it. A line with less space before it than its neighbors stays, because it says what the
/// others belong to.
fn is_far(lines: &[Line], at: usize) -> bool {
    let is_like = |other: usize| {
        let pair = lines.get(at).zip(lines.get(other));
        pair.is_some_and(|(line, other)| {
            line.is_same() && other.is_same() && line.indent == other.indent
        })
    };
    at.checked_sub(1).is_some_and(is_like) && is_like(at + 1)
}

/// A line of the long form: once if both sides are the same, and otherwise each side with its sign.
fn write_line(out: &mut impl Write, line: &Line, color: Color) -> fmt::Result {
    let bar = color.paint(BLUE, "=");
    let indent = " ".repeat(line.indent);
    let aligned = align(line, color);
    if line.is_same() {
        return writeln!(out, "  {bar}     {indent}{}", aligned.expected.text);
    }
    let only = line.only();
    if only != Some(Side::Actual) {
        let sign = color.paint(EXPECTED, "-");
        writeln!(out, "  {bar}   {sign} {indent}{}", aligned.expected.text)?;
    }
    if only != Some(Side::Expected) {
        let sign = color.paint(ACTUAL, "+");
        writeln!(out, "  {bar}   {sign} {indent}{}", aligned.actual.text)?;
    }
    if only.is_none() && aligned.marks.width > 0 {
        let marks = aligned.marks.text.trim_end();
        writeln!(out, "  {bar}     {indent}{marks}")?;
    }
    Ok(())
}

/// Puts the pieces of both sides in the same columns. A gap that a shorter piece leaves is filled
/// after the next space, so that `fn(i32, String)` and `fn(Option[i32], String)` read as
/// `fn(i32,         String)`.
fn align(line: &Line, color: Color) -> Aligned {
    let mut aligned = Aligned::default();
    for piece in &line.pieces {
        match piece.mark {
            Mark::Same => aligned.same(&piece.expected, color),
            Mark::Only(side) => aligned.only(side, piece.text(side), color),
            Mark::Changed | Mark::Fits => aligned.both(piece, color),
        }
    }
    aligned
        .expected
        .text
        .truncate(aligned.expected.text.trim_end().len());
    aligned
        .actual
        .text
        .truncate(aligned.actual.text.trim_end().len());
    aligned
}

impl Aligned {
    fn row(&mut self, side: Side) -> &mut Row {
        match side {
            Side::Expected => &mut self.expected,
            Side::Actual => &mut self.actual,
        }
    }

    /// The column after both sides. A side that is shorter has a gap up to it.
    fn end(&self) -> usize {
        self.expected.width.max(self.actual.width)
    }

    /// Fills the gap of the shorter side, so that both go on in the same column.
    fn fill(&mut self) {
        let end = self.end();
        self.expected.pad_to(end);
        self.actual.pad_to(end);
    }

    /// Text that both sides have.
    fn same(&mut self, text: &str, color: Color) {
        let (head, rest) = match text.split_once(' ') {
            Some((head, rest)) if self.expected.width != self.actual.width => {
                (format!("{head} "), rest)
            }
            Some(_) | None => (String::new(), text),
        };
        for text in [&head, rest] {
            self.expected.push(text, None, color);
            self.actual.push(text, None, color);
            // A gap without a space after it stays until there is one.
            if !head.is_empty() {
                self.fill();
            }
        }
    }

    /// Different text on both sides.
    fn both(&mut self, piece: &Piece, color: Color) {
        self.fill();
        let column = self.end();
        let is_marked = piece.mark == Mark::Changed;
        let paint = |code| is_marked.then_some(code);
        self.expected.push(&piece.expected, paint(EXPECTED), color);
        self.actual.push(&piece.actual, paint(ACTUAL), color);
        if is_marked {
            let texts = [piece.text(Side::Expected), piece.text(Side::Actual)];
            self.mark(column, &texts, '^', color);
        }
    }

    /// Text that only one side has. A comma at its start goes before a gap, next to the item that
    /// it follows. The other side keeps its gap, which can still get a comma of its own.
    fn only(&mut self, side: Side, text: &str, color: Color) {
        let (code, symbol) = match side {
            Side::Expected => (EXPECTED, '-'),
            Side::Actual => (ACTUAL, '+'),
        };
        let end = self.end();
        let row = self.row(side);
        let text = match text.strip_prefix(", ") {
            Some(rest) if row.width < end => {
                row.push(", ", Some(code), color);
                rest
            }
            Some(_) | None => text,
        };
        row.pad_to(end);
        let column = row.width;
        row.push(text, Some(code), color);
        self.mark(column, &[text], symbol, color);
    }

    /// Writes `symbol` under texts that start in `column`. Spaces at the start, as in ` does Log`,
    /// and what separates two items are not marked.
    fn mark(&mut self, column: usize, texts: &[&str], symbol: char, color: Color) {
        let is_between = |c: &char| matches!(c, ' ' | ',');
        let texts = texts.iter().filter(|text| !text.is_empty());
        let spans = texts.map(|text| {
            let start = text.chars().take_while(is_between).count();
            let after = text.chars().rev().take_while(is_between).count();
            start..layout::width(text).saturating_sub(after)
        });
        let whole = spans.reduce(|all, span| all.start.min(span.start)..all.end.max(span.end));
        if let Some(span) = whole {
            let code = if symbol == '-' { EXPECTED } else { ACTUAL };
            self.marks.pad_to(column + span.start);
            let marks = symbol.to_string().repeat(span.len());
            self.marks.push(&marks, Some(code), color);
        }
    }
}
