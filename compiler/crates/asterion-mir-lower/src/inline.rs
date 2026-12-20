//! Inlines small pure functions into their callers before the counts pass.

mod body;
mod mapped;

pub(crate) use body::inline_program;
