//! The package in a folder: its source files, and what the compiler makes of them.

mod compile;
mod input;
pub(crate) mod library;
mod session;
mod sources;

pub(crate) use compile::{
    Code, Compiled, Place, Request, Target, Trust, compile, compile_as, compile_fetched,
    compile_files, compile_silently, compile_tests, is_trusted,
};
pub(crate) use input::{INPUT, compile_to_run};
pub(crate) use session::Session;
pub(crate) use sources::{Files, module_of, root, sources};
