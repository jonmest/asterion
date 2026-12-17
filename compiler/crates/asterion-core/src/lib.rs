//! Core: the smaller form of Asterion that every target starts from (ARC-10).
//!
//! It contains only what can be compiled so far: whole numbers, `Bool`, text that is passed along,
//! tuples, records, sum types, variables, loops, functions, traits, effects, and tests.

mod built_in;
mod display;
mod traits;
mod traits_display;
mod tree;
mod ty;
mod used;

pub use built_in::{BitOperation, BuiltIn, WrappingOperation};
pub use traits::{Evidence, Implementation, Member, Need, Required, Trait, TraitFunction, Used};
pub use tree::{
    Arithmetic, Arm, Body, Clause, Comparison, Effects, Expr, ExprId, Failure, Field, FieldPattern,
    Foreign, Function, Handler, Literal, LoopId, Pattern, PatternId, Program, Return, Start, Step,
    Test, Variable, VariableId,
};
pub use ty::{Float, Integer, Number, Ty};
