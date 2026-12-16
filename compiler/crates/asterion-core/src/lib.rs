//! Core: the smaller form of Asterion that every target starts from (ARC-10).
//!
//! It contains only what can be compiled so far: whole numbers, `Bool`, text that is passed along,
//! tuples, records, sum types, variables, functions, effects, and tests.

mod display;
mod tree;
mod ty;

pub use tree::{
    Arithmetic, Arm, Body, Clause, Comparison, Effects, Expr, ExprId, Field, FieldPattern,
    Function, Handler, Literal, Pattern, PatternId, Program, Return, Step, Test, Variable,
    VariableId,
};
pub use ty::{Integer, Ty};
