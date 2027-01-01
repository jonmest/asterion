//! The kind of number in one word of a flat value.

use asterion_core::{Float, Integer, Ty};

/// The kind of number that one word holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum NumberShape {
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
    /// `f32`
    F32,
    /// `f64`
    F64,
    /// `Bool`
    Bool,
    /// `Char`
    Char,
    /// `()`
    Unit,
    /// `Never`
    Never,
}

impl NumberShape {
    /// The shape of a type of numbers, if it is one.
    pub(crate) fn of(ty: &Ty) -> Option<Self> {
        match ty {
            Ty::Integer(Integer::I8) => Some(Self::I8),
            Ty::Integer(Integer::I16) => Some(Self::I16),
            Ty::Integer(Integer::I32) => Some(Self::I32),
            Ty::Integer(Integer::I64) => Some(Self::I64),
            Ty::Integer(Integer::U8) => Some(Self::U8),
            Ty::Integer(Integer::U16) => Some(Self::U16),
            Ty::Integer(Integer::U32) => Some(Self::U32),
            Ty::Integer(Integer::U64) => Some(Self::U64),
            Ty::Integer(Integer::Usize) => Some(Self::Usize),
            Ty::Float(Float::F32) => Some(Self::F32),
            Ty::Float(Float::F64) => Some(Self::F64),
            Ty::Bool => Some(Self::Bool),
            Ty::Char => Some(Self::Char),
            Ty::Unit => Some(Self::Unit),
            Ty::Never => Some(Self::Never),
            Ty::String
            | Ty::Parameter(_)
            | Ty::Named { .. }
            | Ty::Array(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => None,
        }
    }
}
