//! The grammar of Asterion (`design/spec/09-grammar.md`), one function for each production.

mod atoms;
mod calls;
mod control;
mod deriving;
mod expressions;
mod foreign;
mod items;
mod patterns;
mod records;
mod root;
mod statements;
mod types;

pub(crate) use root::root;
use root::{SEMICOLON, SEMICOLON_OR_COMMA};
