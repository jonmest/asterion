//! Sets of token kinds.

use super::SyntaxKind;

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
    use super::{SyntaxKind, TokenSet};

    #[test]
    fn sets_hold_every_token_but_no_node() {
        let last_token = SyntaxKind::WithKw.max(SyntaxKind::WhileKw);
        assert!(last_token.number() < 128);
        assert!(TokenSet::new(&[last_token]).contains(last_token));
        assert!(!TokenSet::new(&[last_token]).contains(SyntaxKind::Plus));
        assert!(!TokenSet::new(&[last_token]).contains(SyntaxKind::WildcardPat));
    }
}
