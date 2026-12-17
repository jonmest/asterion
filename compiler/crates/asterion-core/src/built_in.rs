//! Functions that every target has itself.

use crate::ty::{Integer, Number};

/// An arithmetic operation whose result can go around at the ends of its type (TYP-43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrappingOperation {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
    /// Multiplication.
    Multiply,
}

impl WrappingOperation {
    /// All of them.
    const ALL: [Self; 3] = [Self::Add, Self::Subtract, Self::Multiply];

    /// Its name in code.
    fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
        }
    }
}

/// An operation on the bits of a whole number (TYP-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOperation {
    /// And.
    And,
    /// Or.
    Or,
    /// Exclusive or.
    Xor,
    /// Shift to the left.
    ShiftLeft,
    /// Shift to the right.
    ShiftRight,
}

impl BitOperation {
    /// All of them.
    const ALL: [Self; 5] = [
        Self::And,
        Self::Or,
        Self::Xor,
        Self::ShiftLeft,
        Self::ShiftRight,
    ];

    /// Its name in code.
    fn name(self) -> &'static str {
        match self {
            Self::And => "bit_and",
            Self::Or => "bit_or",
            Self::Xor => "bit_xor",
            Self::ShiftLeft => "shift_left",
            Self::ShiftRight => "shift_right",
        }
    }
}

/// A function that every target has itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltIn {
    /// Text as it is written in code: in quotes, and with escapes (TYP-50).
    Quote,
    /// The same for a character, which is in single quotes.
    QuoteCharacter,
    /// How many bytes a text needs in UTF-8, as a `usize` (TYP-49).
    ByteLength,
    /// The Unicode scalar values of a text, each as a `Char` (TYP-49).
    Chars,
    /// A text with the given `Char` values (TYP-49).
    FromChars,
    /// Whether text consists of an optional `-` and at least one of the digits `0` to `9` (TYP-53).
    IsWholeNumber,
    /// Whether the number in such a text fits a type.
    Fits(Integer),
    /// The number in such a text, which fits the type.
    Read(Integer),
    /// Converts a number to another type. If no number of that type is equal, the result is the
    /// nearest one, rounded only once. Not for types that the number may not fit.
    Convert(Number, Number),
    /// Drops the fraction of a number and converts it to another type, or gives `None` if it does
    /// not fit.
    TryConvert(Number, Number),
    /// Arithmetic on a whole number that goes around at the ends of its type.
    Wrapping(WrappingOperation, Integer),
    /// An operation on the bits of a whole number.
    Bits(BitOperation, Integer),
    /// How many elements an array has, as a `usize`.
    ArrayLength,
    /// The element of an array at a position. Panics if there is none (EXP-42).
    ArrayElement,
    /// A copy of an array with another element at a position. Panics if there is none. The target
    /// may change the array itself if nobody can tell the difference (EXP-07).
    ArrayWith,
    /// An array with the elements of a list.
    ArrayFromList,
}

impl BuiltIn {
    /// The conversions from a type to each other type.
    fn conversions(from: Number) -> impl Iterator<Item = Self> {
        let others = Number::ALL.into_iter().filter(move |to| *to != from);
        others.flat_map(move |to| [Self::Convert(from, to), Self::TryConvert(from, to)])
    }

    /// The wrapping operations for a type.
    fn wrapping(ty: Integer) -> impl Iterator<Item = Self> {
        WrappingOperation::ALL
            .into_iter()
            .map(move |operation| Self::Wrapping(operation, ty))
    }

    /// The bit operations for a type.
    fn bits(ty: Integer) -> impl Iterator<Item = Self> {
        BitOperation::ALL
            .into_iter()
            .map(move |operation| Self::Bits(operation, ty))
    }

    /// The function with this name in an `extern "intrinsic"` block of the standard library.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let of_types = Integer::ALL.into_iter();
        let of_types = of_types.flat_map(|ty| [Self::Fits(ty), Self::Read(ty)]);
        let conversions = Number::ALL.into_iter().flat_map(Self::conversions);
        let wrapping = Integer::ALL.into_iter().flat_map(Self::wrapping);
        let bits = Integer::ALL.into_iter().flat_map(Self::bits);
        let mut all = [
            Self::Quote,
            Self::QuoteCharacter,
            Self::ByteLength,
            Self::Chars,
            Self::FromChars,
            Self::IsWholeNumber,
            Self::ArrayLength,
            Self::ArrayElement,
            Self::ArrayWith,
            Self::ArrayFromList,
        ]
        .into_iter()
        .chain(of_types)
        .chain(conversions)
        .chain(wrapping)
        .chain(bits);
        all.find(|function| function.name() == name)
    }

    /// Its name.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Quote => "quote".to_owned(),
            Self::QuoteCharacter => "quote_character".to_owned(),
            Self::ByteLength => "byte_length".to_owned(),
            Self::Chars => "text_chars".to_owned(),
            Self::FromChars => "text_from_chars".to_owned(),
            Self::IsWholeNumber => "is_whole_number".to_owned(),
            Self::ArrayLength => "array_length".to_owned(),
            Self::ArrayElement => "array_element".to_owned(),
            Self::ArrayWith => "array_with".to_owned(),
            Self::ArrayFromList => "array_from_list".to_owned(),
            Self::Fits(ty) => format!("fits_{}", ty.name()),
            Self::Read(ty) => format!("read_{}", ty.name()),
            Self::Convert(from, to) => format!("convert_{}_to_{}", from.name(), to.name()),
            Self::TryConvert(from, to) => {
                format!("try_convert_{}_to_{}", from.name(), to.name())
            }
            Self::Wrapping(operation, ty) => {
                format!("wrapping_{}_{}", operation.name(), ty.name())
            }
            Self::Bits(operation, ty) => format!("{}_{}", operation.name(), ty.name()),
        }
    }
}
