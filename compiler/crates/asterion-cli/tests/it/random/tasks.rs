//! Compares the order in which tasks do things with a small model, for programs that are made at
//! random (EFF-24, EFF-36, EFF-46, EFF-47, EFF-23): thousands of them on both targets.
//!
//! A program is a line of numbers. `tasks/making.rs` makes them, `tasks/model` says what each one
//! does by the words of the specification, and `tasks/runs.ast` does it with `std/async`.

mod compare;
mod making;
mod model;
mod steps;
