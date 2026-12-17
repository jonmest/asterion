//! Functions that every target has itself.

use crate::ty::Integer;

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
}

impl BuiltIn {
    /// The function with this name in an `extern "intrinsic"` block of the standard library.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let of_types = Integer::ALL.into_iter();
        let of_types = of_types.flat_map(|ty| [Self::Fits(ty), Self::Read(ty)]);
        let mut all = [
            Self::Quote,
            Self::QuoteCharacter,
            Self::ByteLength,
            Self::IsWholeNumber,
        ]
        .into_iter()
        .chain(of_types);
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
        }
    }
}
