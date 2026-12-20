//! MIR, the code that the native target compiles (ARC-11): every intermediate result has a name,
//! evaluation goes from top to bottom, and control flow is structured. Core is lowered to it, then
//! reference counts are added, and a verifier checks it after each step (ARC-19).

pub mod blocks;
mod calculations;
pub mod ends;
mod lower;
pub mod ownership;
mod print;
mod problem;
mod tree;
mod values;
mod verify;

pub use lower::lower;
pub use problem::{Feature, Problem};
pub use tree::{
    Block, Class, Convention, Function, FunctionId, GlobalId, LabelId, Local, LocalId, Program,
    Statement, Static, StaticField, StaticId, Test,
};
pub use values::{BitOperator, Compared, Comparison, FloatOperator, Operator, TypeBit, Value};
pub use verify::{Mistake, Named, Owned, Place, Since, Stage, What, verify};
