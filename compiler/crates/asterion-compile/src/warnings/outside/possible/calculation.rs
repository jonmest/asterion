//! What a calculation makes of the numbers that go in, and what its result says about them (TYP-65).

use crate::warnings::outside::possible::facts::Limit;
use crate::warnings::outside::possible::numbers::Numbers;

/// How a number is calculated from two others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Operation {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    /// The smaller one of both.
    Least,
    /// The larger one of both.
    Most,
}

impl Operation {
    /// The results of a calculation. `None` if nobody can say.
    pub(crate) fn results(self, left: Option<Numbers>, right: Option<Numbers>) -> Option<Numbers> {
        if self == Self::Multiply {
            // Whatever the other number is, 0 stays 0.
            let is_zero = |part: &Option<Numbers>| part.as_ref().is_some_and(|part| part.has(0));
            if (is_zero(&left) && right.is_none()) || (is_zero(&right) && left.is_none()) {
                return Some(Numbers::all());
            }
        }
        let (left, right) = (left?, right?);
        Some(match self {
            Self::Add => left.plus(&right),
            Self::Subtract => left.plus(&right.negated()),
            Self::Multiply => left.times(&right),
            Self::Divide => left.divided(&right),
            Self::Remainder => left.toward_zero(),
            Self::Least => left.least(&right),
            Self::Most => left.most(&right),
        })
    }

    /// How the result of a calculation with two numbers that are limited in this way is. If they are, nobody
    /// can say whether the result is.
    pub(crate) fn limit(self, left: Limit, right: Limit) -> Limit {
        let is_open = |limit| matches!(limit, Limit::None | Limit::NotLength);
        let is_limited = match self {
            Self::Least => !is_open(left) || !is_open(right),
            // A remainder is smaller than its divisor.
            Self::Remainder => true,
            Self::Add | Self::Subtract | Self::Multiply | Self::Divide | Self::Most => {
                !is_open(left) && !is_open(right)
            }
        };
        if is_limited {
            Limit::Below
        } else {
            Limit::None
        }
    }

    /// How the parts of a calculation are limited if its result is, as `at` after `at + 2 <= items.len()`.
    /// How much smaller they are is not looked at.
    pub(crate) fn limits_before(self, limit: Limit) -> [Limit; 2] {
        let limit = match limit {
            Limit::AtMostLength | Limit::Below => Limit::Below,
            Limit::None | Limit::NotLength => Limit::None,
        };
        match self {
            Self::Add | Self::Multiply | Self::Most => [limit, limit],
            Self::Subtract => [limit, Limit::None],
            Self::Divide | Self::Remainder | Self::Least => [Limit::None, Limit::None],
        }
    }

    /// What the parts can be if the result is one of `results`. The numbers of the parts are given if
    /// they are written in the code. `None` for a part about which that says nothing.
    pub(crate) fn before(
        self,
        [left, right]: [Option<i128>; 2],
        results: &Numbers,
    ) -> [Option<Numbers>; 2] {
        let not_zero = || (!results.has(0)).then(|| Numbers::all().without(0));
        match (self, left, right) {
            (Self::Add, _, Some(right)) => {
                [Some(results.moved(0_i128.saturating_sub(right))), None]
            }
            (Self::Add, Some(left), None) => {
                [None, Some(results.moved(0_i128.saturating_sub(left)))]
            }
            (Self::Subtract, _, Some(right)) => [Some(results.moved(right)), None],
            (Self::Subtract, Some(left), None) => [None, Some(results.negated().moved(left))],
            (Self::Multiply, _, Some(right)) => [Some(results.before_times(right)), None],
            (Self::Multiply, Some(left), None) => [None, Some(results.before_times(left))],
            // A product is not 0 only if no part is, and the rest of a division of 0 is 0.
            (Self::Multiply, None, None) => [not_zero(), not_zero()],
            (Self::Divide, _, Some(right)) => [Some(results.before_divided(right)), None],
            (Self::Divide | Self::Remainder, ..) => [not_zero(), None],
            (Self::Least, _, Some(right)) => [Some(results.before_least(right)), None],
            (Self::Least, Some(left), None) => [None, Some(results.before_least(left))],
            (Self::Most, _, Some(right)) => [Some(results.before_most(right)), None],
            (Self::Most, Some(left), None) => [None, Some(results.before_most(left))],
            (Self::Add | Self::Subtract | Self::Least | Self::Most, ..) => [None, None],
        }
    }
}
