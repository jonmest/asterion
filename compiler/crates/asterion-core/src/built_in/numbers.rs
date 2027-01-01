//! What the traits for numbers ask of a machine, for whatever type of number `Self` is.

use crate::built_in::operations::{BitOperation, FloatOperation, WrappingOperation};
use crate::ty::Number;

/// Something that a function with a body in a trait for numbers does with `Self` (TYP-86). No target
/// sees it: the function is copied for each type of number, and there it is one of the other functions
/// or a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberOperation {
    /// The smallest value of the type.
    Smallest,
    /// The largest one.
    Largest,
    /// Whether the number, without its fraction, is one of a type for whole numbers.
    Fits(Number),
    /// The number in another type, which it fits. For a floating-point type, the nearest one.
    To(Number),
    /// Whether a `u64`, the first argument, is a number of the type.
    TakesWhole,
    /// The number that is equal to a `u64`, which fits. For a floating-point type, the nearest one.
    FromWhole,
    /// The nearest number to an `f64`.
    FromDouble,
    /// Whether the whole number in a text, the first argument, fits the type. The text has the form of
    /// one (TYP-53).
    TextFits,
    /// The number in a text, or 0 if there is none of the type for whole numbers in it.
    FromText,
    /// The infinite number above all others.
    Infinity,
    /// `NaN`
    Nan,
    /// Arithmetic that goes around at the ends of the type (TYP-43).
    Wrapping(WrappingOperation),
    /// Arithmetic that gives `None` if the result does not fit (TYP-43).
    Checked(CheckedOperation),
    /// Arithmetic that stops at the end of the type (TYP-43).
    Saturating(SaturatingOperation),
    /// A whole number raised to a power, which panics if the result does not fit.
    Pow,
    /// A whole number raised to a power, or `None` if the result does not fit.
    TryPow,
    /// An operation on bits (TYP-48).
    Bits(BitOperation),
    /// How many bits are of some kind.
    Count(CountOperation),
    /// A function of a floating-point number (TYP-47).
    Float(FloatOperation),
}

impl NumberOperation {
    /// All of them.
    pub(super) fn all() -> impl Iterator<Item = Self> {
        let own = [
            Self::Smallest,
            Self::Largest,
            Self::TakesWhole,
            Self::FromWhole,
            Self::FromDouble,
            Self::TextFits,
            Self::FromText,
            Self::Infinity,
            Self::Nan,
            Self::Pow,
            Self::TryPow,
        ];
        let conversions = Number::ALL.into_iter();
        let conversions = conversions.flat_map(|to| [Self::Fits(to), Self::To(to)]);
        let wrapping = WrappingOperation::ALL.into_iter().map(Self::Wrapping);
        let checked = CheckedOperation::ALL.into_iter().map(Self::Checked);
        let saturating = SaturatingOperation::ALL.into_iter().map(Self::Saturating);
        let bits = BitOperation::ALL.into_iter().map(Self::Bits);
        let counts = CountOperation::ALL.into_iter().map(Self::Count);
        let floats = FloatOperation::ALL.into_iter().map(Self::Float);
        (own.into_iter()
            .chain(conversions)
            .chain(wrapping)
            .chain(checked)
            .chain(saturating))
        .chain(bits)
        .chain(counts)
        .chain(floats)
    }

    /// Its name in code.
    pub(super) fn name(self) -> String {
        match self {
            Self::Smallest => "number_smallest".to_owned(),
            Self::Largest => "number_largest".to_owned(),
            Self::Fits(to) => format!("number_fits_{}", to.name()),
            Self::To(to) => format!("number_to_{}", to.name()),
            Self::TakesWhole => "number_takes_u64".to_owned(),
            Self::Infinity => "number_infinity".to_owned(),
            Self::Nan => "number_nan".to_owned(),
            Self::FromWhole => "number_from_u64".to_owned(),
            Self::FromDouble => "number_from_f64".to_owned(),
            Self::TextFits => "number_text_fits".to_owned(),
            Self::FromText => "number_from_text".to_owned(),
            Self::Pow => "number_integer_pow".to_owned(),
            Self::TryPow => "number_try_pow".to_owned(),
            Self::Wrapping(operation) => format!("number_wrapping_{}", operation.name()),
            Self::Checked(operation) => format!("number_try_{}", operation.name()),
            Self::Saturating(operation) => format!("number_saturating_{}", operation.name()),
            Self::Bits(operation) => format!("number_{}", operation.name()),
            Self::Count(operation) => format!("number_{}", operation.name()),
            Self::Float(operation) => format!("number_{}", operation.name()),
        }
    }
}

/// An arithmetic operation whose result is `Some`, or `None` if it does not fit (TYP-43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckedOperation {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
    /// Multiplication.
    Multiply,
    /// Division.
    Divide,
    /// Remainder.
    Remainder,
}

impl CheckedOperation {
    /// All of them.
    pub(super) const ALL: [Self; 5] = [
        Self::Add,
        Self::Subtract,
        Self::Multiply,
        Self::Divide,
        Self::Remainder,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
            Self::Divide => "div",
            Self::Remainder => "rem",
        }
    }
}

/// An arithmetic operation whose result stops at the end of its type (TYP-43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaturatingOperation {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
    /// Multiplication.
    Multiply,
}

impl SaturatingOperation {
    /// All of them.
    pub(super) const ALL: [Self; 3] = [Self::Add, Self::Subtract, Self::Multiply];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
        }
    }
}

/// An arithmetic operation on a whole number that a target has itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WholeOperation {
    /// Arithmetic that goes around at the ends of the type (TYP-43).
    Wrapping(WrappingOperation),
    /// Arithmetic that gives `None` if the result does not fit (TYP-43).
    Checked(CheckedOperation),
    /// Arithmetic that stops at the end of the type (TYP-43).
    Saturating(SaturatingOperation),
    /// A number raised to a power, which panics if the result does not fit.
    Pow,
    /// A number raised to a power, or `None` if the result does not fit.
    TryPow,
}

impl WholeOperation {
    /// All of them.
    pub(super) const ALL: [Self; 13] = [
        Self::Wrapping(WrappingOperation::Add),
        Self::Wrapping(WrappingOperation::Subtract),
        Self::Wrapping(WrappingOperation::Multiply),
        Self::Checked(CheckedOperation::Add),
        Self::Checked(CheckedOperation::Subtract),
        Self::Checked(CheckedOperation::Multiply),
        Self::Checked(CheckedOperation::Divide),
        Self::Checked(CheckedOperation::Remainder),
        Self::Saturating(SaturatingOperation::Add),
        Self::Saturating(SaturatingOperation::Subtract),
        Self::Saturating(SaturatingOperation::Multiply),
        Self::Pow,
        Self::TryPow,
    ];

    /// Its name in code, before the name of the type.
    pub(super) fn name(self) -> String {
        match self {
            Self::Wrapping(operation) => format!("wrapping_{}", operation.name()),
            Self::Checked(operation) => format!("try_{}", operation.name()),
            Self::Saturating(operation) => format!("saturating_{}", operation.name()),
            Self::Pow => "integer_pow".to_owned(),
            Self::TryPow => "try_pow".to_owned(),
        }
    }
}

/// Counts bits of a whole number (TYP-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountOperation {
    /// Those that are 1.
    Ones,
    /// The zeros before the first 1.
    LeadingZeros,
    /// The zeros after the last 1.
    TrailingZeros,
}

impl CountOperation {
    /// All of them.
    pub(super) const ALL: [Self; 3] = [Self::Ones, Self::LeadingZeros, Self::TrailingZeros];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Ones => "count_ones",
            Self::LeadingZeros => "leading_zeros",
            Self::TrailingZeros => "trailing_zeros",
        }
    }
}
