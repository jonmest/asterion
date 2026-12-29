//! What the specification says, as data: the rules of the language, and what the compiler knows of
//! the standard library.

pub mod between;
pub mod deriving;
#[rustfmt::skip]
mod generated;
pub mod library;
mod only_on;
mod spec_rule;

pub use only_on::OnlyOn;
pub use spec_rule::SpecRule;
