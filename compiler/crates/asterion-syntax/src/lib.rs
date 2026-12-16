//! Reads Asterion source code into a lossless syntax tree.

pub mod ast;
mod kind;
mod tree;

pub use kind::SyntaxKind;
pub use tree::{Asterion, SyntaxElement, SyntaxNode, SyntaxToken};
