//! Compiles the functions of LLVM's C library, whose files are in `llvm-libc/`, and `memset.cpp` of ours beside
//! them (decision 0133). They need Clang, because LLVM tests them with it.

use std::env;

/// What is compiled. LLVM chooses its way for each function when it is compiled, by the processor.
const FILES: [&str; 5] = [
    "llvm-libc/src/string/memcpy.cpp",
    "llvm-libc/src/string/memmove.cpp",
    "llvm-libc/src/string/memcmp.cpp",
    "llvm-libc/src/strings/bcmp.cpp",
    "memset.cpp",
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=llvm-libc");
    println!("cargo::rerun-if-changed=memset.cpp");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        // The library of C++ is not needed: nothing here is more than a function.
        .cpp_link_stdlib(None)
        .compiler("clang++")
        .files(FILES)
        .std("c++20")
        .opt_level(2)
        .include("llvm-libc")
        .include("llvm-libc/include")
        .define("LIBC_NAMESPACE", "__llvm_libc")
        // The functions get their names in C.
        .define("LIBC_COPT_PUBLIC_PACKAGING", None)
        // From here on, the processor copies faster on its own. The first level of its memory holds 32 KiB.
        .define("LIBC_COPT_MEMCPY_X86_USE_REPMOVSB_FROM_SIZE", "16384")
        // Only the headers of the compiler and those of musl in this repository, on every machine.
        .flag("-nostdlibinc")
        .flag("-isystem")
        .flag("../../musl/include")
        .flag("-ffreestanding")
        // A loop that copies is not made a call of `memcpy`.
        .flag("-fno-builtin")
        .flag("-fno-exceptions")
        .flag("-fno-rtti")
        // Unused functions and data go into sections of their own, so the linker can leave them out.
        .flag("-ffunction-sections")
        .flag("-fdata-sections")
        // A panic aborts the start program, and its calls come from frame pointers.
        .flag("-fno-unwind-tables")
        .flag("-fno-asynchronous-unwind-tables")
        // All of them come into the program, also those that only C calls. Otherwise the one of musl would come
        // in for it, which brings a second `memcpy` along.
        .link_lib_modifier("+whole-archive");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        // What compiled code needs as well (decision 0122). The entry of a program finds out whether it is there.
        build.flag("-march=x86-64-v3");
    }
    build.compile("asterion_memory");
}
