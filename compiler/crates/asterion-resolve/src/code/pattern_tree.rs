//! Patterns, with every name resolved.

use asterion_diag::ErrorReported;
use asterion_span::{NodeId, Symbol};

use crate::code::tree::{ExprId, Literal, LocalId, PatternId};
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
    /// `path"/orders/${id}"`
    Text(TextPattern),
    /// `a | b`
    Or(Box<[PatternId]>),
}

/// A text with values, which takes apart what its tag makes (EXP-68).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPattern {
    /// The function before the text. A text without one is a mistake that the checker reports.
    pub tag: Option<ExprId>,
    /// The fixed pieces of the text. There is always one more than there are values.
    pub fragments: Box<[Symbol]>,
    /// What is in each `${ }`.
    pub values: Box<[PatternId]>,
    /// Which of the values is `..`.
    pub rest: Option<usize>,
    /// The names in it that a variable around the pattern has as well.
    pub shadowed: Box<[Shadowed]>,
    /// The pattern of the steps that the text writes, which is one for an array.
    pub steps: PatternId,
}

/// A new name for which there was a variable before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shadowed {
    /// Where the new one is.
    pub node: NodeId,
    /// The variable from before.
    pub before: LocalId,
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
