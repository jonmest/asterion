//! What all nodes have in common.

use crate::SyntaxNode;

/// A node whose kind is known.
pub trait AstNode: Sized {
    /// Wraps `syntax` if it has the right kind.
    fn cast(syntax: SyntaxNode) -> Option<Self>;

    /// The node itself.
    fn syntax(&self) -> &SyntaxNode;
}
