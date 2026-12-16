# Starter Kit

The configuration for the `compiler/` workspace, ready to copy to the repository root at milestone M0 of the implementation plan. `justfile` goes to the root and `compiler/` next to it.

It was tested on 2026-12-16 with Rust 1.93.1, ast-grep 0.51.4, cargo-deny 0.19.4, cargo-nextest 0.9.128, and typos 1.45.1:
- `just check` passes on the one crate that is included.
- Clippy and ast-grep reported the mistakes planted in a file of deliberately bad code.
- Every ast-grep rule has its own test with good and bad code in `.ast-grep/tests/`, which `just quick` runs.

`ast-grep` has to be installed. On Linux, `sg` is often a different program, so always use the full name.
