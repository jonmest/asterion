//! The runtime library of the native target, and the start of every program compiled for it.
//!
//! An executable is this program, followed by the image of the compiled program (see the crate
//! `asterion-abi`). It finds the image in its own file, maps it, and runs it.

mod arrays;
mod bytes;
mod calls;
mod caught;
mod clock;
mod console;
mod env;
mod exports;
mod failure;
mod fibers;
mod handlers;
mod input;
mod lists;
mod load;
mod memory;
mod numbers;
mod objects;
mod pair;
mod random;
mod reuse;
mod stack;
mod start;
mod system;
mod table;
mod tasks;
mod tests;
mod text;
mod upward;
mod values;

#[global_allocator]
static ALLOCATOR: reuse::Allocator = reuse::Allocator;

fn main() {
    start::run();
}
