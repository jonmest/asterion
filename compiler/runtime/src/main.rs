//! The runtime library of the native target, and the start of every program compiled for it.
//!
//! An executable is this program, followed by the image of the compiled program (see the crate
//! `asterion-abi`). It finds the image in its own file, maps it, and runs it.

#[cfg(test)]
mod contracts;
mod coverage;
mod exports;
mod freeing;
mod load;
mod processor;
mod start;
mod stopping;
mod table;
mod tests;

use asterion_runtime_objects::reuse;

#[global_allocator]
static ALLOCATOR: reuse::Allocator = reuse::Allocator;

fn main() {
    start::run();
}
