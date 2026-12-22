//! Prints a description of text, and decides which of its lines break.

use std::iter;

use crate::doc::{Doc, Hug, Moves};

/// Whether the lines of a group break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Flat,
    Broken,
    /// Like `Broken`, while it is measured whether what is inside of a [`Doc::Hug`] can start on this
    /// line. Another one in it has to start there as well.
    Hugging,
}

/// A piece that still has to be printed.
#[derive(Debug, Clone, Copy)]
struct Piece<'doc> {
    indent: usize,
    mode: Mode,
    doc: &'doc Doc,
}

impl<'doc> Piece<'doc> {
    /// Another piece with the same surroundings.
    fn with(self, doc: &'doc Doc) -> Self {
        Self { doc, ..self }
    }
}

struct Printer<'doc> {
    out: String,
    width: usize,
    column: usize,
    pieces: Vec<Piece<'doc>>,
    /// Comments for the end of the current line.
    suffixes: Vec<&'doc str>,
}

const INDENT: usize = 2;

/// Prints `doc` with lines of at most `width` characters where possible.
pub(crate) fn print(doc: &Doc, width: usize) -> String {
    let mut printer = Printer {
        out: String::new(),
        width,
        column: 0,
        pieces: vec![Piece {
            indent: 0,
            mode: Mode::Broken,
            doc,
        }],
        suffixes: Vec::new(),
    };
    while let Some(piece) = printer.pieces.pop() {
        printer.piece(piece);
    }
    printer.end_line();
    printer.out
}

impl<'doc> Printer<'doc> {
    fn piece(&mut self, piece: Piece<'doc>) {
        let Piece { indent, mode, doc } = piece;
        match doc {
            Doc::Text(text) => self.text(text),
            Doc::Line if mode == Mode::Flat => self.text(" "),
            Doc::SoftLine | Doc::Blank if mode == Mode::Flat => {}
            Doc::BreakParent => {}
            Doc::Line | Doc::SoftLine | Doc::HardLine => {
                self.end_line();
                self.out.push('\n');
                self.out.extend(iter::repeat_n(' ', indent));
                self.column = indent;
            }
            Doc::Blank => {
                self.end_line();
                self.out.push('\n');
            }
            Doc::Shared(content) => self.pieces.push(piece.with(content)),
            Doc::Concat(parts) => {
                let parts = parts.iter().rev();
                self.pieces.extend(parts.map(|part| piece.with(part)));
            }
            Doc::Indent(content) => self.pieces.push(Piece {
                indent: indent + INDENT,
                mode,
                doc: content,
            }),
            Doc::Hanging(content) => {
                let is_under = self.line_starts_with_closing_bracket();
                self.pieces.push(Piece {
                    indent: indent + if is_under { 0 } else { INDENT },
                    mode,
                    doc: content,
                });
            }
            Doc::Group {
                content, broken, ..
            } => {
                let flat = mode == Mode::Flat || !broken && self.fits(content, self.column);
                let mode = if flat { Mode::Flat } else { Mode::Broken };
                self.pieces.push(Piece {
                    indent,
                    mode,
                    doc: content,
                });
            }
            Doc::Value { content, moves } => self.value(piece, content, *moves),
            Doc::IfBroken { broken, flat } => {
                self.text(if mode == Mode::Broken { broken } else { flat });
            }
            Doc::LineSuffix(comment) => self.suffixes.push(comment),
            Doc::Hug(hug) => self.hug(piece, hug),
        }
    }

    /// Whether the line that is being printed starts with a bracket or a text that ends there.
    fn line_starts_with_closing_bracket(&self) -> bool {
        let line = self.out.rsplit('\n').next().unwrap_or_default();
        let line = line.trim_start();
        line.starts_with([')', ']', '}']) || line.starts_with("\"\"\"")
    }

    /// Prints `content` after `=` or `=>`, on the next line if it fits there in one piece but not
    /// on this line, or if it has to be `alone` and does not fit on this line.
    fn value(&mut self, piece: Piece<'doc>, content: &'doc Doc, moves: Moves) {
        let next_line = piece.indent + INDENT;
        let breaks = content.forces_break();
        let moves = piece.mode == Mode::Broken
            && (breaks || !self.fits(content, self.column + 1))
            && match moves {
                Moves::ToStandAlone => {
                    let hug = content.as_hug();
                    !hug.is_some_and(|hug| self.opens(piece, hug, self.column + 1))
                }
                Moves::ToStayWhole => !breaks && self.fits(content, next_line),
            };
        if moves {
            let piece = Piece {
                indent: next_line,
                ..piece
            };
            self.pieces.push(piece.with(content));
            self.piece(piece.with(&Doc::HardLine));
        } else {
            self.pieces.push(piece.with(content));
            self.text(" ");
        }
    }

    /// Whether the brackets of `hug` open on this line if it starts at `column`, and only what is
    /// inside of them is on other lines.
    fn opens(&self, piece: Piece<'doc>, hug: &'doc Hug, column: usize) -> bool {
        let is_short = piece.mode == Mode::Flat
            || !hug.otherwise.forces_break() && self.fits(&hug.otherwise, column);
        if is_short {
            return false;
        }
        let on_line = vec![(Mode::Flat, &hug.before), (Mode::Flat, &hug.last)];
        if !hug.last.forces_break() && self.fits_all(on_line, column, &self.pieces) {
            return true;
        }
        let stays_whole = hug.whole.as_ref().is_some_and(|whole| {
            let indent = piece.indent + whole.levels * INDENT;
            !whole.content.forces_break() && self.fits(&whole.content, indent)
        });
        let start = vec![(Mode::Flat, &hug.before), (Mode::Hugging, &hug.last)];
        !stays_whole && self.fits_all(start, column, &self.pieces)
    }

    fn hug(&mut self, piece: Piece<'doc>, hug: &'doc Hug) {
        if self.opens(piece, hug, self.column) {
            self.pieces.push(piece.with(&hug.last));
            self.pieces.push(Piece {
                mode: Mode::Flat,
                ..piece.with(&hug.before)
            });
        } else {
            self.pieces.push(piece.with(&hug.otherwise));
        }
    }

    fn text(&mut self, text: &str) {
        self.out.push_str(text);
        match text.rsplit_once('\n') {
            Some((_, last_line)) => self.column = last_line.chars().count(),
            None => self.column += text.chars().count(),
        }
    }

    /// Adds comments and removes spaces at the end of the line.
    fn end_line(&mut self) {
        for comment in self.suffixes.drain(..) {
            self.out.push(' ');
            self.out.push_str(comment);
        }
        self.out.truncate(self.out.trim_end_matches(' ').len());
    }

    /// Whether `content` fits on one line if it starts at `column`, together with what follows up to
    /// the next place where a line can break.
    fn fits(&self, content: &'doc Doc, column: usize) -> bool {
        self.fits_all(vec![(Mode::Flat, content)], column, &self.pieces)
    }

    /// Like [`Self::fits`], for several pieces, each with its own mode. The first is printed first.
    /// `following` is what comes after them, the next piece last.
    fn fits_all(
        &self,
        mut pieces: Vec<(Mode, &'doc Doc)>,
        column: usize,
        following: &[Piece<'doc>],
    ) -> bool {
        let mut left = self.width.saturating_sub(column);
        pieces.reverse();
        let mut following = following.iter().enumerate().rev();
        loop {
            let (mode, doc) = match pieces.pop() {
                Some(next) => next,
                None => match following.next() {
                    // A value that would go on the next line ends this one.
                    Some((index, piece)) if self.moves(*piece, index) => return true,
                    Some((_, piece)) => (piece.mode, piece.doc),
                    None => return true,
                },
            };
            let text = match measured(mode, doc, &mut pieces) {
                Measured::Text(text) => text,
                Measured::LineEnds => return true,
                Measured::DoesNotFit => return false,
            };
            let (first_line, has_more) = text
                .split_once('\n')
                .map_or((text, false), |(first, _)| (first, true));
            let Some(rest) = left.checked_sub(first_line.chars().count()) else {
                return false;
            };
            if has_more {
                return true;
            }
            left = rest;
        }
    }

    /// Whether `piece`, at `index` in the pieces that are still to be printed, is a value that
    /// would go on the next line because it fits there in one piece or has to be alone.
    fn moves(&self, piece: Piece<'doc>, index: usize) -> bool {
        let Doc::Value { content, moves } = piece.doc else {
            return false;
        };
        let after = self.pieces.get(..index).unwrap_or_default();
        if content.forces_break() {
            let starts_here = content.as_hug().is_some();
            return *moves == Moves::ToStandAlone && !starts_here && piece.mode == Mode::Broken;
        }
        piece.mode == Mode::Broken
            && self.fits_all(vec![(Mode::Flat, content)], piece.indent + INDENT, after)
    }
}

/// What a piece adds to a line that is measured.
enum Measured<'doc> {
    Text(&'doc str),
    LineEnds,
    DoesNotFit,
}

/// Measures `doc` itself, and adds what is inside of it to `pieces`.
fn measured<'doc>(
    mode: Mode,
    doc: &'doc Doc,
    pieces: &mut Vec<(Mode, &'doc Doc)>,
) -> Measured<'doc> {
    let text = match doc {
        Doc::Text(text) => text.as_str(),
        Doc::Line if mode == Mode::Flat => " ",
        Doc::Line | Doc::SoftLine | Doc::Blank | Doc::HardLine if mode != Mode::Flat => {
            return Measured::LineEnds;
        }
        Doc::HardLine => return Measured::DoesNotFit,
        Doc::IfBroken { broken, .. } if mode != Mode::Flat => broken,
        Doc::IfBroken { flat, .. } => flat,
        Doc::Concat(parts) => {
            pieces.extend(parts.iter().rev().map(|part| (mode, part)));
            ""
        }
        Doc::Hug(hug) if mode == Mode::Hugging => {
            pieces.extend([(mode, &hug.last), (Mode::Flat, &hug.before)]);
            ""
        }
        Doc::Hug(hug) => {
            pieces.push((mode, &hug.otherwise));
            ""
        }
        Doc::Indent(content) | Doc::Hanging(content) => {
            pieces.push((mode, content));
            ""
        }
        Doc::Shared(content) => {
            pieces.push((mode, content));
            ""
        }
        Doc::Value { content, .. } => {
            pieces.push((mode, content));
            " "
        }
        Doc::Group {
            content, broken, ..
        } => {
            let breaks = *broken && mode == Mode::Flat;
            pieces.push((if breaks { Mode::Broken } else { mode }, content));
            ""
        }
        Doc::Line | Doc::SoftLine | Doc::Blank | Doc::BreakParent | Doc::LineSuffix(_) => "",
    };
    Measured::Text(text)
}

#[cfg(test)]
mod tests {
    use super::print;
    use crate::doc::Doc;

    fn call() -> Doc {
        let arguments = [Doc::SoftLine, "a,".into(), Doc::Line, "b".into()];
        Doc::from([
            "f(".into(),
            Doc::from(arguments).indent(),
            Doc::SoftLine,
            ")".into(),
        ])
        .group()
    }

    #[test]
    fn groups_break_when_they_do_not_fit() {
        assert_eq!(print(&call(), 7), "f(a, b)");
        assert_eq!(print(&call(), 6), "f(\n  a,\n  b\n)");
    }

    #[test]
    fn what_follows_a_group_counts() {
        assert_eq!(print(&[call(), "?".into()].into(), 7), "f(\n  a,\n  b\n)?");
        assert_eq!(
            print(&[call(), Doc::HardLine, "long text".into()].into(), 7),
            "f(a, b)\nlong text"
        );
    }

    #[test]
    fn comments_go_to_the_end_of_the_line() {
        let doc = [
            "a".into(),
            Doc::LineSuffix("// c".into()),
            ";".into(),
            Doc::HardLine,
            "b".into(),
        ];
        assert_eq!(print(&doc.into(), 80), "a; // c\nb");
    }

    #[test]
    fn a_group_breaks_when_it_is_longer_than_it_may_be() {
        let pair = || Doc::from(["a".into(), Doc::Line, "b".into()]);
        assert_eq!(print(&pair().group_within(3), 80), "a b");
        assert_eq!(print(&pair().group_within(2), 80), "a\nb");
    }

    #[test]
    fn what_hangs_stands_under_a_closing_bracket() {
        let hanging = || Doc::Hanging(Box::new(Doc::from([Doc::HardLine, ".c".into()])));
        assert_eq!(print(&["a".into(), hanging()].into(), 80), "a\n  .c");
        assert_eq!(
            print(&[call(), hanging()].into(), 6),
            "f(\n  a,\n  b\n)\n.c"
        );
    }
}
