//! The runtime library of the native target, and the start of every program compiled for it.
//!
//! An executable is this program, followed by the image of the compiled program (see the crate
//! `asterion-abi`). It finds the image in its own file, maps it, and runs it.

mod calls;
mod caught;
mod clock;
mod console;
mod env;
mod exports;
mod failure;
mod fibers;
mod input;
mod load;
mod random;
mod stack;
mod start;
mod system;
mod table;
mod tasks;
mod tests;

use asterion_runtime_objects::reuse;

#[global_allocator]
static ALLOCATOR: reuse::Allocator = reuse::Allocator;

fn main() {
    start::run();
}
