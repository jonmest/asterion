//! Core: the smaller form of Asterion that every target starts from (ARC-10).
//!
//! It contains only what can be compiled so far: whole numbers, `Bool`, text that is passed along,
//! tuples, records, sum types, variables, functions, failures, and tests.

mod display;
mod tree;
mod ty;

pub use tree::{
    Arithmetic, Arm, Body, Comparison, Effects, Expr, ExprId, Field, FieldPattern, Function,
    Literal, Pattern, PatternId, Program, Step, Test, Variable, VariableId,
};
pub use ty::{Integer, Ty};
