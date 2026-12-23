//! Splits text into tokens. Nothing is dropped: the tokens together are exactly the text.

mod cursor;
mod lex;
mod literals;
mod token;

pub(crate) use lex::{BIT_OPERATORS, Lexed, lex};
pub(crate) use token::{Token, slice};
