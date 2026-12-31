//! MIR, the code that the native target compiles (ARC-11): every intermediate result has a name,
//! evaluation goes from top to bottom, and control flow is structured. Core is lowered to it, then
//! reference counts are added, and a verifier checks it after each step (ARC-19).

pub mod blocks;
mod calculations;
pub mod change;
pub mod ends;
mod homes;
pub mod names;
pub mod ownership;
pub mod print;
mod shared;
mod tree;
mod values;

pub use asterion_abi::PlaceStep;
pub use homes::{Homes, Stay, Stays};
pub use shared::Shared;
pub use tree::{
    Block, Class, Convention, Effect, EffectId, Function, FunctionId, GlobalId, Holds, LabelId,
    Local, LocalId, Member, MemberId, Program, Site, SiteId, Statement, Static, StaticField,
    StaticId, Test,
};
pub use values::{
    BitOperator, Compared, Comparison, CountOperator, FloatOperator, Operator, Taken, TypeBit,
    Unfit, Value,
};
