//! Machine code for Linux on x86-64 and arm64 from MIR, with Cranelift, and the image of the program that the
//! runtime library loads (see `asterion-abi` and `design/decisions/0029-the-native-spine.md`).

mod cells;
mod conversions;
mod counts;
mod debug;
mod facts;
mod function;
mod image;
mod numbers;
mod objects;
mod problem;
mod symbols;
mod values;

pub use asterion_abi::{Machine, StartMark};
pub use image::{Size, clif, compile, executable, executable_for_debugger, size};
pub use problem::Problem;
