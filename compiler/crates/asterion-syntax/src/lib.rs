//! Reads Asterion source code into a lossless syntax tree.
//!
//! Parsing one file depends on nothing but its text (ARC-06), always gives a tree that prints back
//! to the same text (ARC-05), and never fails: problems are listed in [`Parse::errors`] (ARC-02).

mod answers;
pub mod ast;
mod error;
mod grammar;
mod kind;
mod lexer;
mod parse;
mod parser;
mod tree;
mod walk;

pub use answers::{Answers, Rewritten, code_range, last_values, without_resume};
pub use error::{Said, SyntaxError, SyntaxFix};
pub use kind::{SyntaxKind, is_keyword, is_word};
pub use parse::{Entry, Parse, parse, parse_as};
pub use tree::{
    Asterion, SyntaxElement, SyntaxNode, SyntaxToken, child_tokens, descendant_tokens,
    documentation, handlers, is_whole, other_names,
};
pub use walk::{Identity, Step, Walk};
