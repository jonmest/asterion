//! Translates one MIR function to Cranelift.

mod control;
mod translator;

pub(crate) use self::translator::{Given, LastCall, RESULTS, Translator, signature, trusted};
