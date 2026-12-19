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

use crate::layout::{self, Line, Mark};
use crate::terminal::{BLUE, Color};

/// The columns that a line of a type may take, so that a message fits in 100.
const LIMIT: usize = 84;

const GREEN: &str = "32";
const RED: &str = "31";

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
    for line in &lines {
        write_line(out, line, color)?;
    }
    Ok(())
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
        let sign = color.paint(GREEN, "-");
        writeln!(out, "  {bar}   {sign} {indent}{}", aligned.expected.text)?;
    }
    if only != Some(Side::Expected) {
        let sign = color.paint(RED, "+");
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
    // The gaps that are still to be filled on each side.
    let mut gaps = (0, 0);
    for piece in &line.pieces {
        if piece.mark == Mark::Same {
            match piece.expected.split_once(' ') {
                Some((head, rest)) if gaps != (0, 0) => {
                    aligned.both(&format!("{head} "), color);
                    aligned.fill(&mut gaps);
                    aligned.both(rest, color);
                }
                Some(_) | None => aligned.both(&piece.expected, color),
            }
            continue;
        }
        aligned.fill(&mut gaps);
        let column = aligned.actual.width;
        let (expected, actual) = (layout::width(&piece.expected), layout::width(&piece.actual));
        let (paint_expected, paint_actual, symbol) = match piece.mark {
            Mark::Changed => (Some(GREEN), Some(RED), Some(('^', RED))),
            Mark::Only(Side::Expected) => (Some(GREEN), None, Some(('-', GREEN))),
            Mark::Only(Side::Actual) => (None, Some(RED), Some(('+', RED))),
            Mark::Fits | Mark::Same => (None, None, None),
        };
        aligned
            .expected
            .push(&piece.expected, paint_expected, color);
        aligned.actual.push(&piece.actual, paint_actual, color);
        let wide = expected.max(actual);
        if let Some((symbol, code)) = symbol {
            // Spaces at the start, as in ` does Log`, are not marked.
            let spaces = |text: &str| text.chars().take_while(|c| *c == ' ').count();
            let texts = [&piece.expected, &piece.actual].into_iter();
            let texts = texts.filter(|text| !text.is_empty());
            let lead = texts.map(|text| spaces(text)).min().unwrap_or(0);
            aligned.marks.pad_to(column + lead);
            let marks = symbol.to_string().repeat(wide - lead);
            aligned.marks.push(&marks, Some(code), color);
        }
        gaps = (wide - expected, wide - actual);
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
    fn both(&mut self, text: &str, color: Color) {
        self.expected.push(text, None, color);
        self.actual.push(text, None, color);
    }

    /// Fills the gaps, so that both sides go on in the same column.
    fn fill(&mut self, gaps: &mut (usize, usize)) {
        self.expected.pad(gaps.0);
        self.actual.pad(gaps.1);
        *gaps = (0, 0);
    }
}
