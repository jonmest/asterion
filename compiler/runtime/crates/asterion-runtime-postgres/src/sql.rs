//! What a statement says, as far as the client has to know it before it is sent.

mod lexer;
mod manners;
mod splitter;

pub(crate) use manners::{Manners, manners};
pub(crate) use splitter::{Script, script};
