//! What compiled code needs of a processor.

/// What compiled code uses of an x86-64 processor besides what each of them has: the level x86-64-v3, but for what
/// no compiled code uses (decision 0122). Intel makes such processors since 2013, AMD since 2015, and every large cloud has
/// them. The names are those of the instruction sets, as Rust writes them.
///
/// Compiled code runs only after the runtime library found all of them, so an older processor gives a sentence and not a
/// crash.
pub const X64_NEEDS: [&str; 12] = [
    "sse3",
    "ssse3",
    "sse4.1",
    "sse4.2",
    "popcnt",
    "cmpxchg16b",
    "avx",
    "avx2",
    "bmi1",
    "bmi2",
    "fma",
    "lzcnt",
];
