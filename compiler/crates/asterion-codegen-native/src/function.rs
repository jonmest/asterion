//! Translates one MIR function to Cranelift.

mod arrays;
mod control;
mod exits;
mod floats;
mod kinds;
mod locals;
mod once;
mod sharing;
mod translator;

pub(crate) use self::kinds::Kind;
pub(crate) use self::locals::type_of;
pub(crate) use self::translator::{
    AfterPanic, Given, LastCall, RESULTS, Translator, signature, signature_of, trusted,
};
