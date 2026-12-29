//! Asterion code from `.proto` files (PRG-74): records for messages, sum types for `enum`s, and an
//! effect for each service, as people write them, with what the library needs of them.

mod describe;
mod files;
mod library;
mod make;
mod names;
mod problem;
mod read;
mod write;

pub use library::MODULES as LIBRARY_MODULES;
pub use make::{Load, Module, make, of_library};
pub use problem::{Problem, ProblemKind};
