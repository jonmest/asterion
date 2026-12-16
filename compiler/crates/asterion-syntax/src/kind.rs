//! The kinds of tokens and nodes.

#[rustfmt::skip]
mod generated;

pub use generated::SyntaxKind;
use generated::{KEYWORDS, KINDS};

pub(crate) use generated::PUNCTUATION;

impl SyntaxKind {
    /// The words that describe a token in error messages.
    pub fn description(self) -> &'static str {
        let entry = KINDS.get(usize::from(self.number()));
        entry.map_or("code", |(_, description)| description)
    }

    /// Whether a token has no meaning for the parser.
    pub const fn is_trivia(self) -> bool {
        TokenSet::new(&[
            Self::ByteOrderMark,
            Self::Whitespace,
            Self::LineComment,
            Self::DocComment,
            Self::BlockComment,
        ])
        .contains(self)
    }

    /// Whether a token is a comment of any sort.
    pub const fn is_comment(self) -> bool {
        TokenSet::new(&[Self::LineComment, Self::DocComment, Self::BlockComment]).contains(self)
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

/// A set of token kinds. Nodes cannot be members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TokenSet(u128);

impl TokenSet {
    pub(crate) const fn new(kinds: &[SyntaxKind]) -> Self {
        match kinds {
            [] => Self(0),
            [first, rest @ ..] => Self(Self::new(rest).0 | 1 << first.number()),
        }
    }

    pub(crate) const fn contains(self, kind: SyntaxKind) -> bool {
        let number = kind.number();
        number < 128 && self.0 >> number & 1 == 1
    }

    pub(crate) const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{KEYWORDS, KINDS, SyntaxKind, TokenSet};

    #[test]
    fn numbers_and_kinds_match() {
        for (index, (kind, _)) in KINDS.iter().enumerate() {
            assert_eq!(usize::from(kind.number()), index);
            assert_eq!(SyntaxKind::from_number(kind.number()), *kind);
        }
        assert_eq!(SyntaxKind::from_number(u16::MAX), SyntaxKind::Error);
    }

    #[test]
    fn sets_hold_every_token_but_no_node() {
        let last_token = SyntaxKind::WithKw.max(SyntaxKind::WhileKw);
        assert!(last_token.number() < 128);
        assert!(TokenSet::new(&[last_token]).contains(last_token));
        assert!(!TokenSet::new(&[last_token]).contains(SyntaxKind::Plus));
        assert!(!TokenSet::new(&[last_token]).contains(SyntaxKind::WildcardPat));
    }

    // [LEX-11]
    #[test]
    fn every_keyword_is_found() {
        for (word, kind) in KEYWORDS {
            assert_eq!(SyntaxKind::keyword(word), Some(*kind));
        }
        assert_eq!(KEYWORDS.len(), 36);
        assert_eq!(SyntaxKind::keyword("from"), None);
    }
}
