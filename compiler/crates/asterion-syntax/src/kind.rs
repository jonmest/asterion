//! The kinds of tokens and nodes.

#[rustfmt::skip]
mod generated;
mod syntax_kind;
mod token_set;

pub use generated::SyntaxKind;

pub(crate) use generated::PUNCTUATION;
pub(crate) use token_set::TokenSet;
