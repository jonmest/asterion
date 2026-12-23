//! The rules of the language specification, for diagnostics and `asterion doc`.

#[rustfmt::skip]
mod generated;
mod only_on;
mod spec_rule;

pub use only_on::OnlyOn;
pub use spec_rule::SpecRule;
