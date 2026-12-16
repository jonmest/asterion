//! Reads Asterion source code into a lossless syntax tree.

pub mod ast;
mod error;
mod kind;
mod lexer;
mod tree;

pub use error::SyntaxError;
pub use kind::SyntaxKind;
pub use tree::{Asterion, SyntaxElement, SyntaxNode, SyntaxToken};
