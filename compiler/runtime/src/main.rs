//! The runtime library of the native target, and the start of every program compiled for it.
//!
//! An executable is this program, followed by the image of the compiled program (see the crate
//! `asterion-abi`). It finds the image in its own file, maps it, and runs it.

#[cfg(test)]
mod border;
#[cfg(test)]
mod contracts;
mod coverage;
mod exports;
mod freeing;
mod load;
#[cfg(target_arch = "x86_64")]
mod processor;
mod start;
mod stopping;
mod table;
mod tests;

// Only for the functions of C in it.
use asterion_runtime_memory as _;
use asterion_runtime_objects::reuse;

#[global_allocator]
static ALLOCATOR: reuse::Allocator = reuse::Allocator;

fn main() {
    start::run();
}
