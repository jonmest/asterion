//! What can be asked about a kind.

use super::TokenSet;
use super::generated::{KEYWORDS, KINDS, SyntaxKind, WORDS};

/// Tokens without a meaning for the parser.
const TRIVIA: TokenSet = TokenSet::new(&[
    SyntaxKind::ByteOrderMark,
    SyntaxKind::Whitespace,
    SyntaxKind::LineComment,
    SyntaxKind::DocComment,
    SyntaxKind::BlockComment,
]);

const COMMENTS: TokenSet = TokenSet::new(&[
    SyntaxKind::LineComment,
    SyntaxKind::DocComment,
    SyntaxKind::BlockComment,
]);

const ASSIGNMENTS: TokenSet = TokenSet::new(&[
    SyntaxKind::Eq,
    SyntaxKind::PlusEq,
    SyntaxKind::MinusEq,
    SyntaxKind::StarEq,
    SyntaxKind::SlashEq,
    SyntaxKind::PercentEq,
]);

impl SyntaxKind {
    /// The words that describe a token in error messages.
    #[must_use]
    pub fn description(self) -> &'static str {
        let entry = KINDS.get(usize::from(self.number()));
        entry.map_or("code", |(_, description)| description)
    }

    /// Whether a token has no meaning for the parser.
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        TRIVIA.contains(self)
    }

    /// Whether a token is a comment of any sort.
    #[must_use]
    pub const fn is_comment(self) -> bool {
        COMMENTS.contains(self)
    }

    /// Whether a token stands between a place and its new value: `=`, or an operator with it
    /// (GRM-10).
    #[must_use]
    pub const fn is_assignment(self) -> bool {
        ASSIGNMENTS.contains(self)
    }

    /// Whether this token is one of the words that cannot be a name.
    pub(crate) fn is_keyword_token(self) -> bool {
        KEYWORDS.iter().any(|(_, kind)| *kind == self)
    }

    /// The keyword that is written like this.
    pub(crate) fn keyword(text: &str) -> Option<Self> {
        let index = KEYWORDS
            .binary_search_by_key(&text, |(word, _)| word)
            .ok()?;
        KEYWORDS.get(index).map(|(_, kind)| *kind)
    }

    #[expect(
        clippy::as_conversions,
        reason = "the only way to get the number of an enum variant"
    )]
    pub(crate) const fn number(self) -> u16 {
        self as u16
    }

    pub(crate) fn from_number(number: u16) -> Self {
        let entry = KINDS.get(usize::from(number));
        entry.map_or(Self::Error, |(kind, _)| *kind)
    }
}

/// Whether the text is a word of the language, which may still be a name at most places (GRM-06).
#[must_use]
pub fn is_word(text: &str) -> bool {
    is_keyword(text) || WORDS.iter().any(|(word, _)| *word == text)
}

/// Whether the text is a reserved word, which cannot be a name (LEX-11).
#[must_use]
pub fn is_keyword(text: &str) -> bool {
    SyntaxKind::keyword(text).is_some()
}

#[cfg(test)]
mod tests {
    use super::{KEYWORDS, KINDS, SyntaxKind};

    #[test]
    fn numbers_and_kinds_match() {
        for (index, (kind, _)) in KINDS.iter().enumerate() {
            assert_eq!(usize::from(kind.number()), index);
            assert_eq!(SyntaxKind::from_number(kind.number()), *kind);
        }
        assert_eq!(SyntaxKind::from_number(u16::MAX), SyntaxKind::Error);
    }

    // [LEX-11]
    #[test]
    fn every_keyword_is_found() {
        for (word, kind) in KEYWORDS {
            assert_eq!(SyntaxKind::keyword(word), Some(*kind));
        }
        assert_eq!(KEYWORDS.len(), 20);
        assert_eq!(SyntaxKind::keyword("from"), None);
    }
}
