//! Patterns in Core.

use crate::tree::{Literal, PatternId, VariableId};

/// What a value is compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    /// Fits everything.
    Any,
    /// Keeps the value in a variable, if it fits the pattern inside.
    Variable(VariableId, Option<PatternId>),
    /// Fits a single value.
    Literal(Literal),
    /// Looks into a tuple.
    Tuple(Box<[PatternId]>),
    /// Looks at the first elements of an array.
    Array {
        /// The elements.
        elements: Box<[PatternId]>,
        /// How many elements the array can have.
        length: Length,
        /// What the array of the elements that are left is compared with, if somebody wants it. Then the
        /// array can have more.
        rest: Option<PatternId>,
    },
    /// Looks into a record, or fits one variant of a sum type.
    Fields {
        /// The name of the variant, if the type is a sum type.
        variant: Option<String>,
        /// The fields that matter.
        fields: Box<[FieldPattern]>,
    },
    /// Looks at what an `opaque` type wraps.
    Wrapped(PatternId),
    /// Fits if one of the patterns does. All of them have the same variables, which get their
    /// values from the first one that fits.
    Or(Box<[PatternId]>),
}

/// How many elements an array has, compared with a pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length {
    /// As many as the pattern.
    Same,
    /// As many as the pattern, or more.
    SameOrMore,
}

/// What a field is compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldPattern {
    /// Its name.
    pub name: String,
    /// The pattern.
    pub pattern: PatternId,
}
