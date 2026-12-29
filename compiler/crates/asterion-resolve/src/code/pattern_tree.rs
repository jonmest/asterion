//! Patterns, with every name resolved.

use asterion_diag::ErrorReported;
use asterion_span::{NodeId, Symbol};

use crate::code::tree::{Literal, LocalId, PatternId};
use crate::modules::names::Constructor;

/// What a value is compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    /// Code with an error that was reported.
    Error(ErrorReported),
    /// `_`
    Wildcard,
    /// `-5`
    Literal(Sign, Literal),
    /// `x`, or `x @ p`
    Variable(LocalId, Option<PatternId>),
    /// `None`, or `Some(x)`
    Constructor {
        /// The type or variant.
        constructor: Constructor,
        /// The patterns in parentheses, if there are any.
        payload: Option<Box<[PatternId]>>,
    },
    /// `Order { id, .. }`
    Record {
        /// The type or variant, if it is written.
        constructor: Option<Constructor>,
        /// The fields.
        fields: Box<[FieldPattern]>,
        /// Whether `..` follows.
        rest: Rest,
    },
    /// `(a, b)`
    Tuple(Box<[PatternId]>),
    /// `[a, b]` or `[a, ..rest]`
    List {
        /// The first elements.
        elements: Box<[PatternId]>,
        /// What the elements after them are compared with, if there may be more.
        rest: Option<PatternId>,
    },
    /// `a | b`
    Or(Box<[PatternId]>),
}

/// Whether a number in a pattern has a minus sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sign {
    /// It has none.
    Plus,
    /// It has one.
    Minus,
}

/// Whether a record pattern ends with `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    /// All fields are listed.
    Nothing,
    /// Other fields do not matter.
    Ignored,
}

/// `status: Open` in a pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldPattern {
    /// The name of the field.
    pub name: Symbol,
    /// What it is compared with.
    pub pattern: PatternId,
    /// Its place.
    pub node: NodeId,
}
