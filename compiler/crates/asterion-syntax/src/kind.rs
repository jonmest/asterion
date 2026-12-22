//! The kinds of tokens and nodes.

#[rustfmt::skip]
mod generated;
mod syntax_kind;
mod token_set;

pub use generated::SyntaxKind;
pub use syntax_kind::{is_keyword, is_word};

pub(crate) use generated::{PUNCTUATION, WORDS};
pub(crate) use token_set::TokenSet;
