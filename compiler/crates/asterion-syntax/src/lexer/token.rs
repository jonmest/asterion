//! Pieces of the text.

use std::ops::Range;

use asterion_span::TextRange;

use crate::SyntaxKind;

/// A piece of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Token {
    pub(crate) kind: SyntaxKind,
    pub(crate) range: TextRange,
}

/// The part of `text` in `range`.
pub(crate) fn slice(text: &str, range: TextRange) -> &str {
    let range: Range<usize> = range.into();
    text.get(range).unwrap_or_default()
}
