//! Says where a program for x86-64 begins: at `asterion_entry` of `src/processor.rs`, which goes on to musl.

use std::env;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        println!("cargo::rustc-link-arg-bins=-Wl,-e,asterion_entry");
        // A start program for x86-64 is static PIE. Packing its relative relocations into `DT_RELR`
        // keeps the start from walking a 24-byte entry for each address; arm64 starts at a fixed
        // address and has none (decision 0031).
        println!("cargo::rustc-link-arg-bins=-Wl,-z,pack-relative-relocs");
    }
    // A panic aborts and its calls come from the frame pointers, so nothing looks up the
    // `.eh_frame_hdr` table at the start of a program.
    println!("cargo::rustc-link-arg-bins=-Wl,--no-eh-frame-hdr");
}
