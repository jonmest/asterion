//! `memcpy`, `memmove`, `memset`, `memcmp`, and `bcmp` of LLVM's C library, in place of those of musl (decision 0133).
//!
//! Nobody calls anything of this crate by its name. Rust and C call these functions for every piece of memory that is
//! copied, filled, or compared, and a program that uses this crate has them.

#[cfg(test)]
mod tests;
