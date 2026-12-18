//! Turns source files into Core.
//!
//! [`compile`] runs all steps, from text to checked code. If there is no error, it then turns each
//! function and test into Core.

mod code;
mod compilation;
mod files;
mod project;
mod start;

pub use compilation::{Compilation, compile, compile_packages};
pub use files::{Dependency, Package, Source};
