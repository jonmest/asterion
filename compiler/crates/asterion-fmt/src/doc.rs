//! A description of text with places where lines can break, and a printer that decides which of
//! them do.

use std::iter;
use std::rc::Rc;

/// Text with optional line breaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Doc {
    /// Text that is printed as it is. It may contain line breaks.
    Text(String),
    /// A line break, or a space if the surrounding group is on one line.
    Line,
    /// A line break, or nothing if the surrounding group is on one line.
    SoftLine,
    /// Always a line break.
    HardLine,
    /// An additional empty line, if the surrounding group is broken.
    Blank,
    /// Several pieces after each other.
    Concat(Vec<Doc>),
    /// Lines in here are indented by one more level.
    Indent(Box<Doc>),
    /// Is put on one line if it fits. If `broken`, it never is.
    Group { content: Box<Doc>, broken: bool },
    /// Text that depends on whether the surrounding group is broken.
    IfBroken {
        broken: &'static str,
        flat: &'static str,
    },
    /// What follows `=` or `=>`. Goes on the next line if that keeps it in one piece.
    Value(Box<Doc>),
    /// A comment that goes to the end of the current line.
    LineSuffix(String),
    /// `before` on one line and the start of `last` right after it, as in `f(a, fn() {`, if that
    /// fits. Otherwise `otherwise`.
    Hug {
        before: Box<Doc>,
        last: Box<Doc>,
        otherwise: Box<Doc>,
    },
    /// A piece that is also used somewhere else, such as in both ways of writing a [`Self::Hug`].
    Shared(Rc<Doc>),
}

impl Doc {
    pub(crate) fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    pub(crate) fn nothing() -> Self {
        Self::Concat(Vec::new())
    }

    pub(crate) fn indent(self) -> Self {
        Self::Indent(Box::new(self))
    }

    /// Tries to keep the content on one line.
    pub(crate) fn group(self) -> Self {
        let broken = self.forces_break();
        Self::Group {
            content: Box::new(self),
            broken,
        }
    }

    /// Whether the content cannot be on one line.
    pub(crate) fn forces_break(&self) -> bool {
        match self {
            Self::HardLine | Self::Blank | Self::LineSuffix(_) => true,
            Self::Group { broken, .. } => *broken,
            Self::Concat(parts) => parts.iter().any(Self::forces_break),
            Self::Indent(content) | Self::Value(content) => content.forces_break(),
            Self::Hug { otherwise, .. } => otherwise.forces_break(),
            Self::Shared(content) => content.forces_break(),
            Self::Text(text) => text.contains('\n'),
            Self::Line | Self::SoftLine | Self::IfBroken { .. } => false,
        }
    }
}

impl From<&str> for Doc {
    fn from(text: &str) -> Self {
        Self::text(text)
    }
}

impl<const N: usize> From<[Doc; N]> for Doc {
    fn from(parts: [Doc; N]) -> Self {
        Self::Concat(parts.into())
    }
}

/// Whether the lines of a group break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Flat,
    Broken,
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
            Doc::Group { content, broken } => {
                let flat = !broken && self.fits(content, self.column);
                let mode = if flat { Mode::Flat } else { Mode::Broken };
                self.pieces.push(Piece {
                    indent,
                    mode,
                    doc: content,
                });
            }
            Doc::Value(content) => self.value(piece, content),
            Doc::IfBroken { broken, flat } => {
                self.text(if mode == Mode::Broken { broken } else { flat });
            }
            Doc::LineSuffix(comment) => self.suffixes.push(comment),
            Doc::Hug {
                before,
                last,
                otherwise,
            } => self.hug(piece, [before, last, otherwise]),
        }
    }

    /// Prints `content` after `=` or `=>`, on the next line if it fits there in one piece but not
    /// on this line.
    fn value(&mut self, piece: Piece<'doc>, content: &'doc Doc) {
        let next_line = piece.indent + INDENT;
        let moves = piece.mode == Mode::Broken
            && !content.forces_break()
            && !self.fits(content, self.column + 1)
            && self.fits(content, next_line);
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

    /// Prints a [`Doc::Hug`].
    fn hug(&mut self, piece: Piece<'doc>, [before, last, otherwise]: [&'doc Doc; 3]) {
        let pieces = vec![(Mode::Flat, before), (piece.mode, last)];
        if self.fits_all(pieces, self.column, &self.pieces) {
            self.pieces.push(piece.with(last));
            self.pieces.push(Piece {
                mode: Mode::Flat,
                ..piece.with(before)
            });
        } else {
            self.pieces.push(piece.with(otherwise));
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
            let text = match doc {
                Doc::Text(text) => text.as_str(),
                Doc::Line if mode == Mode::Flat => " ",
                Doc::Line | Doc::SoftLine | Doc::Blank | Doc::HardLine if mode == Mode::Broken => {
                    return true;
                }
                Doc::HardLine => return false,
                Doc::IfBroken { broken, flat } => {
                    if mode == Mode::Broken {
                        broken
                    } else {
                        flat
                    }
                }
                Doc::Concat(parts) => {
                    pieces.extend(parts.iter().rev().map(|part| (mode, part)));
                    ""
                }
                Doc::Indent(content)
                | Doc::Hug {
                    otherwise: content, ..
                } => {
                    pieces.push((mode, content));
                    ""
                }
                Doc::Shared(content) => {
                    pieces.push((mode, content));
                    ""
                }
                Doc::Value(content) => {
                    pieces.push((mode, content));
                    " "
                }
                Doc::Group { content, broken } => {
                    pieces.push((if *broken { Mode::Broken } else { mode }, content));
                    ""
                }
                Doc::Line | Doc::SoftLine | Doc::Blank | Doc::LineSuffix(_) => "",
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
    /// would go on the next line because it fits there in one piece.
    fn moves(&self, piece: Piece<'doc>, index: usize) -> bool {
        let Doc::Value(content) = piece.doc else {
            return false;
        };
        let after = self.pieces.get(..index).unwrap_or_default();
        piece.mode == Mode::Broken
            && !content.forces_break()
            && self.fits_all(vec![(Mode::Flat, content)], piece.indent + INDENT, after)
    }
}

#[cfg(test)]
mod tests {
    use super::{Doc, print};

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
}
