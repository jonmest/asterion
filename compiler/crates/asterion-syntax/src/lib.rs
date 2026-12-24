//! Reads Asterion source code into a lossless syntax tree.
//!
//! Parsing one file depends on nothing but its text (ARC-06), always gives a tree that prints back
//! to the same text (ARC-05), and never fails: problems are listed in [`Parse::errors`] (ARC-02).

pub mod ast;
mod error;
mod grammar;
mod kind;
mod lexer;
mod parse;
mod parser;
mod tree;

pub use error::{Said, SyntaxError, SyntaxFix};
pub use kind::{SyntaxKind, is_keyword, is_word};
pub use parse::{Entry, Parse, parse, parse_as};
pub use tree::{
    Asterion, SyntaxElement, SyntaxNode, SyntaxToken, WalkEvent, child_tokens, count_inside,
    descendant_tokens, documentation, is_whole, other_names,
};
