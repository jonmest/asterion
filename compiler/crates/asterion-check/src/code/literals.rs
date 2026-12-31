//! Literals, and whether numbers fit their types (LEX-13, LEX-14, TYP-85).

pub(crate) mod calculated;
pub(crate) mod generic;
pub(crate) mod numbers;

pub(crate) use calculated::Calculation;
pub(crate) use numbers::{Number, ZeroDivision};
