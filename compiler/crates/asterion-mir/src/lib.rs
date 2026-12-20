//! MIR, the code that the native target compiles (ARC-11): every intermediate result has a name,
//! evaluation goes from top to bottom, and control flow is structured. Core is lowered to it, then
//! reference counts are added, and a verifier checks it after each step (ARC-19).

mod calculations;
mod counts;
mod ends;
mod lower;
mod panics;
mod print;
mod problem;
mod release;
mod slip;
mod tree;
mod verify;

pub use counts::add_counts;
pub use lower::lower;
pub use problem::{Feature, Problem};
pub use release::release_early;
pub use slip::{Slip, make_slip};
pub use tree::{
    BitOperator, Block, Class, Compared, Comparison, Convention, FloatOperator, Function,
    FunctionId, GlobalId, LabelId, Local, LocalId, Operator, Program, Statement, Static,
    StaticField, StaticId, Test, TypeBit, Value,
};
pub use verify::{Mistake, Named, Owned, Place, Since, Stage, What, verify};
