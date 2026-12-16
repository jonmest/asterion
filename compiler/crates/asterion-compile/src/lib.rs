//! Runs all steps on the files of a program, from text to checked code.

mod compilation;
mod files;
mod project;

pub use compilation::{Compilation, compile};
pub use files::Source;
