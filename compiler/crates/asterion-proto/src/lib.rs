//! Asterion code from `.proto` files (PRG-74): records for messages, sum types for `enum`s, and an
//! effect for each service, as people write them, with what `std/proto` and `std/grpc` need.

mod describe;
mod files;
mod library;
mod make;
mod names;
mod problem;
mod read;
mod write;

pub use make::{Load, Module, make, of_library};
pub use problem::{Problem, ProblemKind};
