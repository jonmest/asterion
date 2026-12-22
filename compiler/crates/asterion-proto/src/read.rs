//! Reading `.proto` files: tokens, and a tree from them.

mod messages;
mod options;
mod parser;
mod tokens;
pub(crate) mod tree;

pub(crate) use parser::read;
