//! Compiles ML-KEM-768 of mlkem-native, whose files are in `mlkem-native/`, with the C compiler that
//! `ring` and `SQLite` are compiled with (decision 0067).

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=mlkem-native");
    cc::Build::new()
        .include("mlkem-native/mlkem")
        // This file includes all others, so that their functions can stay inside of it.
        .file("mlkem-native/mlkem/mlkem_native.c")
        .define("MLK_CONFIG_PARAMETER_SET", "768")
        .define("MLK_CONFIG_INTERNAL_API_QUALIFIER", "static")
        // The random bytes come from the caller.
        .define("MLK_CONFIG_NO_RANDOMIZED_API", None)
        // The compiler compares the functions with their declarations in `mlkem_native.h`.
        .define("MLK_CHECK_APIS", None)
        .std("c99")
        // Unused functions and data go into sections of their own, so the linker can leave them out.
        .flag("-ffunction-sections")
        .flag("-fdata-sections")
        // A panic aborts the start program, and its calls come from frame pointers.
        .flag("-fno-unwind-tables")
        .flag("-fno-asynchronous-unwind-tables")
        // What the authors test, also for how long it takes. A test build of Rust would ask for none.
        .opt_level(3)
        .flag_if_supported("-fstack-clash-protection")
        .warnings_into_errors(false)
        .compile("asterion_mlkem768");
}
