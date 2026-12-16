//! Types in Core.

use std::fmt;

/// A type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ty {
    /// A type for whole numbers.
    Integer(Integer),
    /// `Bool`
    Bool,
    /// `String`
    String,
    /// `Unit`
    Unit,
    /// `Never`
    Never,
}

/// The types for whole numbers (TYP-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integer {
    /// `i8`
    I8,
    /// `i16`
    I16,
    /// `i32`
    I32,
    /// `i64`
    I64,
    /// `u8`
    U8,
    /// `u16`
    U16,
    /// `u32`
    U32,
    /// `u64`
    U64,
    /// `usize`
    Usize,
}

impl Integer {
    /// Its name in code.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::Usize => "usize",
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Integer(integer) => integer.name(),
            Self::Bool => "Bool",
            Self::String => "String",
            Self::Unit => "Unit",
            Self::Never => "Never",
        })
    }
}
