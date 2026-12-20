//! Machine code for x86-64 Linux from MIR, with Cranelift, and the image of the program that the
//! runtime library loads (see `asterion-abi` and `design/decisions/0029-the-native-spine.md`).

mod conversions;
mod counts;
mod facts;
mod function;
mod image;
mod image_statics;
mod numbers;
mod objects;
mod problem;
mod symbols;
mod values;

pub use image::{Size, clif, compile, executable, size};
pub use problem::Problem;
