//! Values from outside the program that reach an operation that can panic (TYP-65).

mod found;
mod order;
mod possible;
mod program;
mod report;
mod table;
mod taint;
mod walk;

pub(crate) use program::warnings;
pub use report::is_from_outside;
