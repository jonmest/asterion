//! Says where a program for x86-64 begins: at `asterion_entry` of `src/processor.rs`, which goes on to musl.

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        println!("cargo::rustc-link-arg-bins=-Wl,-e,asterion_entry");
    }
}
