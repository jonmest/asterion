//! Arithmetic and comparisons of numbers, with the checks of overflow and division by zero
//! (TYP-43, TYP-44), and the order of floating-point numbers with `NaN` (TYP-47).

mod arithmetic;
mod divide;

pub(crate) use arithmetic::Operands;
