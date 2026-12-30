//! What a comparison of two whole numbers says about the left one (TYP-65).

use asterion_resolve::BinaryOperator;

use crate::warnings::outside::possible::facts::{Condition, Known, Limit};
use crate::warnings::outside::possible::numbers::Numbers;

/// A comparison. The other three are the opposite of one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comparison {
    Equal,
    Less,
    AtMost,
}

/// Whether a comparison holds where the operator does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turned {
    Yes,
    No,
}

/// What a number is compared with, if that is no number in the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum With {
    Length,
    Something,
}

impl Comparison {
    /// The comparison of an operator. `None` for an operator that compares nothing.
    pub(crate) fn of(operator: BinaryOperator) -> Option<(Self, Turned)> {
        Some(match operator {
            BinaryOperator::Equal => (Self::Equal, Turned::No),
            BinaryOperator::NotEqual => (Self::Equal, Turned::Yes),
            BinaryOperator::Less => (Self::Less, Turned::No),
            BinaryOperator::GreaterOrEqual => (Self::Less, Turned::Yes),
            BinaryOperator::LessOrEqual => (Self::AtMost, Turned::No),
            BinaryOperator::Greater => (Self::AtMost, Turned::Yes),
            BinaryOperator::Or
            | BinaryOperator::And
            | BinaryOperator::Range
            | BinaryOperator::RangeInclusive
            | BinaryOperator::Add
            | BinaryOperator::Subtract
            | BinaryOperator::Multiply
            | BinaryOperator::Divide
            | BinaryOperator::Remainder => return None,
        })
    }

    /// The same for the right side: `a < b` is the opposite of `b <= a`.
    pub(crate) fn mirrored(self) -> (Self, Turned) {
        match self {
            Self::Equal => (Self::Equal, Turned::No),
            Self::Less => (Self::AtMost, Turned::Yes),
            Self::AtMost => (Self::Less, Turned::Yes),
        }
    }

    /// The numbers for which a comparison with this one holds, and the others.
    pub(crate) fn with_number(self, number: i128) -> [Known; 2] {
        let from = |low| Numbers::between(low, i128::MAX);
        let up_to = |high| Numbers::between(i128::MIN, high);
        let numbers = match self {
            Self::Equal => [Numbers::one(number), Numbers::all().without(number)],
            Self::Less => [up_to(number.saturating_sub(1)), from(number)],
            Self::AtMost => [up_to(number), from(number.saturating_add(1))],
        };
        numbers.map(Known::numbers)
    }

    /// How large a number can be if a comparison with this holds, and if not.
    pub(crate) fn with_other(self, with: With) -> [Known; 2] {
        // At most a length is one too many for a position, and at most anything else may be right.
        let (at_most, different) = match with {
            With::Length => (Limit::AtMostLength, Limit::NotLength),
            With::Something => (Limit::Below, Limit::None),
        };
        let limits = match self {
            Self::Equal => [at_most, different],
            Self::Less => [Limit::Below, Limit::None],
            Self::AtMost => [at_most, Limit::None],
        };
        limits.map(Known::limit)
    }
}

impl Turned {
    pub(crate) fn turn(self, condition: Condition) -> Condition {
        match self {
            Self::Yes => condition.flipped(),
            Self::No => condition,
        }
    }
}
