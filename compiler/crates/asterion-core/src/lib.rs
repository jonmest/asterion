//! Core: the smaller form of Asterion that every target starts from (ARC-10).
//!
//! It contains only what can be compiled so far: whole numbers, `Bool`, text that is passed along,
//! tuples, records, sum types, variables, loops, functions, traits, effects, and tests.

mod built_in;
mod calls;
mod copies;
mod display;
mod foreign;
mod in_place;
mod pattern;
mod traits;
mod tree;
mod ty;
mod whole;

pub use built_in::{
    Arithmetic, AsyncOperation, BitOperation, BuiltIn, CellOperation, CheckedOperation,
    CodingOperation, CollectionOperation, Comparison, CompressOperation, CountOperation,
    CryptoOperation, FloatOperation, GrpcOperation, HttpOperation, NoticeOperation,
    NumberOperation, RegexOperation, RunOperation, SaturatingOperation, SqliteOperation,
    TestOperation, TextOperation, WholeOperation, WrappingOperation, ZoneOperation,
};
pub use calls::{Inside, Listed, Place, Places, Point};
pub use foreign::{FieldShape, Foreign, FunctionShape, Shape, VariantShape, Variants};
pub use in_place::{Around, Holds, InPlace, Natively, Reason, Refusal, Repeat};
pub use pattern::{FieldPattern, Length, Pattern};
pub use traits::{
    ChosenType, Evidence, Implementation, Member, Need, Required, Trait, TraitFunction, Used,
};
pub use tree::{
    Arm, Body, Clause, Effects, Expr, ExprId, Failure, Field, Function, Handler, Literal, LoopId,
    PatternId, Program, Return, Start, Step, Stopped, Test, Variable, VariableId,
};
pub use ty::{
    Associated, Choice, Closing, Declarations, Declared, Definition, EffectDeclaration, FieldType,
    Fixed, Float, FunctionType, Integer, Number, OperationType, Ty, TypeDeclaration, VariantType,
};
pub use whole::{
    Beginning, CodeOf, Collection, ForLoop, FoundBy, HandlerOf, Known, LibraryCode, Links, OrderOf,
    Reach, ReachedFrom, SharedArguments, Unreachable, Walk, Walked, Ways, goes_on_after_resume,
    resumes_inside_handle,
};
