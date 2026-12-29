//! Translates one MIR function to Cranelift.

mod control;
mod exits;
mod once;
mod sharing;
mod translator;

pub(crate) use self::translator::{Given, LastCall, RESULTS, Translator, signature, trusted};
