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

/// The direct child tokens of `node`, including trivia.
pub fn child_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
}

/// Every token inside `node` in source order, including trivia.
pub fn descendant_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    node.descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
}

/// The doc comment directly before a declaration, a field, or a variant, which the parser puts into
/// its node. Without `///`, and empty if there is none.
#[must_use]
pub fn documentation(node: &SyntaxNode) -> String {
    let comments = child_tokens(node).filter(|token| token.kind() == SyntaxKind::DocComment);
    let lines = comments.map(|token| {
        let text = token.text().trim_end();
        let text = text.strip_prefix("///").unwrap_or(text);
        text.strip_prefix(' ').unwrap_or(text).to_owned()
    });
    lines.collect::<Vec<_>>().join("\n")
}
