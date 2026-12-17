//! Functions that every target has itself.

use crate::ty::{Integer, Number};

/// A function that every target has itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltIn {
    /// Text as it is written in code: in quotes, and with escapes (TYP-50).
    Quote,
    /// The same for a character, which is in single quotes.
    QuoteCharacter,
    /// How many bytes a text needs in UTF-8, as a `usize` (TYP-49).
    ByteLength,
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
}

impl BuiltIn {
    /// The conversions from a type to each other type.
    fn conversions(from: Number) -> impl Iterator<Item = Self> {
        let others = Number::ALL.into_iter().filter(move |to| *to != from);
        others.flat_map(move |to| [Self::Convert(from, to), Self::TryConvert(from, to)])
    }

    /// The function with this name in an `extern "intrinsic"` block of the standard library.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let of_types = Integer::ALL.into_iter();
        let of_types = of_types.flat_map(|ty| [Self::Fits(ty), Self::Read(ty)]);
        let conversions = Number::ALL.into_iter().flat_map(Self::conversions);
        let mut all = [
            Self::Quote,
            Self::QuoteCharacter,
            Self::ByteLength,
            Self::IsWholeNumber,
        ]
        .into_iter()
        .chain(of_types)
        .chain(conversions);
        all.find(|function| function.name() == name)
    }

    /// Its name.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Quote => "quote".to_owned(),
            Self::QuoteCharacter => "quote_character".to_owned(),
            Self::ByteLength => "byte_length".to_owned(),
            Self::IsWholeNumber => "is_whole_number".to_owned(),
            Self::Fits(ty) => format!("fits_{}", ty.name()),
            Self::Read(ty) => format!("read_{}", ty.name()),
            Self::Convert(from, to) => format!("convert_{}_to_{}", from.name(), to.name()),
            Self::TryConvert(from, to) => {
                format!("try_convert_{}_to_{}", from.name(), to.name())
            }
        }
    }
}
