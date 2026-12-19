//! MIR, the code that the native target compiles (ARC-11): every intermediate result has a name,
//! evaluation goes from top to bottom, and control flow is structured. Core is lowered to it, then
//! reference counts are added, and a verifier checks it after each step (ARC-19).

mod calculations;
mod counts;
mod lower;
mod print;
mod problem;
mod tree;

pub use counts::add_counts;
pub use lower::lower;
pub use problem::{Feature, Problem};
pub use tree::{
    BitOperator, Block, Class, Compared, Comparison, Convention, FloatOperator, Function,
    FunctionId, GlobalId, LabelId, Local, LocalId, Operator, Program, Statement, Static,
    StaticField, StaticId, Test, TypeBit, Value,
};
