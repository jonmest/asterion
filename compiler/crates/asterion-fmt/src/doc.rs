//! A description of text with places where lines can break, and a printer that decides which of
//! them do.

use std::iter;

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
            Self::HardLine | Self::LineSuffix(_) => true,
            Self::Group { broken, .. } => *broken,
            Self::Concat(parts) => parts.iter().any(Self::forces_break),
            Self::Indent(content) | Self::Value(content) => content.forces_break(),
            Self::Text(text) => text.contains('\n'),
            Self::Line | Self::SoftLine | Self::Blank | Self::IfBroken { .. } => false,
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
            Doc::Value(content) => {
                let next_line = indent + INDENT;
                let moves = mode == Mode::Broken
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
            Doc::IfBroken { broken, flat } => {
                self.text(if mode == Mode::Broken { broken } else { flat });
            }
            Doc::LineSuffix(comment) => self.suffixes.push(comment),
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
        let mut left = self.width.saturating_sub(column);
        let mut pieces = vec![(Mode::Flat, content)];
        let mut following = self.pieces.iter().rev();
        let mut next = |pieces: &mut Vec<_>| {
            let next = pieces.pop();
            next.or_else(|| following.next().map(|piece| (piece.mode, piece.doc)))
        };
        while let Some((mode, doc)) = next(&mut pieces) {
            let text = match doc {
                Doc::Text(text) => text.as_str(),
                Doc::Line if mode == Mode::Flat => " ",
                Doc::Line | Doc::SoftLine | Doc::HardLine if mode == Mode::Broken => return true,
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
                Doc::Indent(content) => {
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
        true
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
