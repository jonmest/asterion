# `asterion-runtime-memory`

`memcpy`, `memmove`, `memset`, `memcmp`, and `bcmp` for native programs, in place of those of musl, which are slow for
short pieces (decision 0133). It uses nothing but `cc` to compile them.

## What is in it

- **`llvm-libc/`.** The files of the C library of [LLVM](https://github.com/llvm/llvm-project) 23.1.8 that four of these
  functions and the filling of memory need, unchanged, and the license. `SHA256SUMS` has the commit that they are from
  and a digest of each. `cargo xtask check` reports a file that was changed, added, or removed.
- **`memset.cpp`.** `memset` on the function of LLVM, with a way of its own for large pieces.
- **`build.rs`.** Compiles them with `clang++`, for the processors that compiled code is for, with the headers of the
  compiler and those of musl in `compiler/runtime/musl/`.

## What callers rely on

- A program that uses this crate has these functions and no others with these names. Nobody calls them by the crate.
- On x86-64 they use AVX2. So the entry of a program (`compiler/runtime/src/processor.rs`) asks for it before the first of
  them runs.
- They do not compare secrets: `memcmp` ends at the first difference.

## `unsafe`

Only in the tests, which call the functions and map the pages that nobody may read.

## Taking a new version

1. Check out the folder `libc` of the tag at `github.com/llvm/llvm-project`.
2. Copy the files that `clang++ -MM` names for `memcpy.cpp`, `memmove.cpp`, and `memcmp.cpp` of `src/string`,
   `bcmp.cpp` of `src/strings`, and `memset.cpp` here, with the settings of `build.rs`, for both processors, and
   `LICENSE.TXT`. Write `SHA256SUMS` again, and the version in `licenses/text.rs` of `xtask` and here.
3. Run the tests, and measure pieces of all sizes. Decision 0133 has the numbers of this version, and says what else was
   compared once: do that again.

## Tests

`cargo test -p asterion-runtime-memory --target x86_64-unknown-linux-musl` in `compiler/runtime`.
