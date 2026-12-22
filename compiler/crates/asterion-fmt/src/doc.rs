//! A description of text with places where lines can break.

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
    /// Nothing, but the group around it breaks.
    BreakParent,
    /// An additional empty line, if the surrounding group is broken.
    Blank,
    /// Several pieces after each other.
    Concat(Vec<Doc>),
    /// Lines in here are indented by one more level.
    Indent(Box<Doc>),
    /// Like [`Self::Indent`], except after a line that starts with a closing bracket: then it
    /// stands under that bracket.
    Hanging(Box<Doc>),
    /// Is put on one line if it fits. If `broken`, it never is.
    Group {
        content: Box<Doc>,
        broken: bool,
        /// How long it is on one line.
        length: usize,
    },
    /// Text that depends on whether the surrounding group is broken.
    IfBroken {
        broken: &'static str,
        flat: &'static str,
    },
    /// What follows `=` or `=>`.
    Value { content: Box<Doc>, moves: Moves },
    /// A comment that goes to the end of the current line.
    LineSuffix(String),
    /// `f(a, fn() {` and what follows, if that much fits on the line.
    Hug(Box<Hug>),
    /// A piece that is also used somewhere else, such as in both ways of writing a [`Self::Hug`].
    Shared(Rc<Doc>),
}

/// Two ways to write something whose last part has brackets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hug {
    /// What is on one line, with the start of `last` right after it.
    pub(crate) before: Doc,
    pub(crate) last: Doc,
    /// What is written if it is short enough for one line, or if the start does not fit.
    pub(crate) otherwise: Doc,
    pub(crate) whole: Option<Whole>,
}

/// A part of a [`Hug`] that is better kept in one piece: if it fits on a line of its own, the other
/// way is taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Whole {
    pub(crate) content: Doc,
    /// How many levels it is indented on that line.
    pub(crate) levels: usize,
}

/// When a value goes on the next line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moves {
    /// If that keeps it in one piece.
    ToStayWhole,
    /// Whenever it takes several lines and does not start as a [`Doc::Hug`].
    ToStandAlone,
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
        self.group_within(usize::MAX)
    }

    /// Keeps the content on one line only if it is at most `most` characters long.
    pub(crate) fn group_within(self, most: usize) -> Self {
        let length = self.length();
        let broken = self.forces_break() || length > most;
        Self::Group {
            content: Box::new(self),
            broken,
            length,
        }
    }

    /// How long the content is on one line.
    pub(crate) fn length(&self) -> usize {
        match self {
            Self::Text(text) => text.chars().count(),
            Self::Line => 1,
            Self::Concat(parts) => parts.iter().map(Self::length).sum(),
            Self::Indent(content) | Self::Hanging(content) => content.length(),
            Self::Value { content, .. } => content.length() + 1,
            Self::Group { length, .. } => *length,
            Self::IfBroken { flat, .. } => flat.chars().count(),
            Self::Hug(hug) => hug.otherwise.length(),
            Self::Shared(content) => content.length(),
            Self::SoftLine
            | Self::HardLine
            | Self::BreakParent
            | Self::Blank
            | Self::LineSuffix(_) => 0,
        }
    }

    /// The [`Hug`] that this is, if it is nothing else.
    pub(crate) fn as_hug(&self) -> Option<&Hug> {
        match self {
            Self::Hug(hug) => Some(hug),
            Self::Shared(content) => content.as_hug(),
            Self::Concat(parts) => match parts.as_slice() {
                [only] => only.as_hug(),
                _ => None,
            },
            Self::Text(_)
            | Self::Line
            | Self::SoftLine
            | Self::HardLine
            | Self::BreakParent
            | Self::Blank
            | Self::Indent(_)
            | Self::Hanging(_)
            | Self::Group { .. }
            | Self::IfBroken { .. }
            | Self::Value { .. }
            | Self::LineSuffix(_) => None,
        }
    }

    /// Whether the content cannot be on one line.
    pub(crate) fn forces_break(&self) -> bool {
        match self {
            Self::HardLine | Self::BreakParent | Self::Blank | Self::LineSuffix(_) => true,
            Self::Group { broken, .. } => *broken,
            Self::Concat(parts) => parts.iter().any(Self::forces_break),
            Self::Indent(content) | Self::Hanging(content) | Self::Value { content, .. } => {
                content.forces_break()
            }
            Self::Hug(hug) => hug.otherwise.forces_break(),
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
