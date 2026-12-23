//! Literals, and whether numbers fit their types (LEX-13, LEX-14, TYP-85).

pub(crate) mod generic;
pub(crate) mod numbers;

pub(crate) use numbers::{Number, ZeroDivision};
