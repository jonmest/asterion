//! The lossless syntax tree (ARC-05).

use crate::SyntaxKind;

/// Connects `rowan`, which knows nothing about Asterion, with [`SyntaxKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Asterion {}

impl rowan::Language for Asterion {
    type Kind = SyntaxKind;

    fn kind_from_raw(raw: rowan::SyntaxKind) -> SyntaxKind {
        SyntaxKind::from_number(raw.0)
    }

    fn kind_to_raw(kind: SyntaxKind) -> rowan::SyntaxKind {
        rowan::SyntaxKind(kind.number())
    }
}

/// A node of the syntax tree, with access to its parent and siblings.
pub type SyntaxNode = rowan::SyntaxNode<Asterion>;
/// A token of the syntax tree. Comments and whitespace are tokens too.
pub type SyntaxToken = rowan::SyntaxToken<Asterion>;
/// A node or a token.
pub type SyntaxElement = rowan::SyntaxElement<Asterion>;
