//! Core: the smaller form of Asterion that every target starts from (ARC-10).
//!
//! It contains only what can be compiled so far: whole numbers, `Bool`, text that is passed along,
//! variables, calls, and tests.

mod display;
mod tree;
mod ty;

pub use tree::{
    Arithmetic, Arm, Body, Comparison, Expr, ExprId, Function, Literal, Pattern, Program, Step,
    Test, Variable, VariableId,
};
pub use ty::{Integer, Ty};
