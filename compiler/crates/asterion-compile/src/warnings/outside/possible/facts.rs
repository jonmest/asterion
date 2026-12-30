//! What the comparisons on the way to a place in the code say about numbers (TYP-65).

use std::collections::BTreeMap;

use crate::warnings::outside::possible::numbers::Numbers;
use crate::warnings::outside::possible::values::NumberId;

/// How a number was compared with something that is no number in the code, such as the length of an
/// array.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum Limit {
    /// It was not, or it can still be as large as before.
    #[default]
    None,
    /// It is not a length.
    NotLength,
    /// It is a length or less, so it can be the first position after the last one.
    AtMostLength,
    /// It is less than something.
    Below,
}

impl Limit {
    /// What is known if both hold.
    pub(crate) fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Below, _)
            | (_, Self::Below)
            | (Self::NotLength, Self::AtMostLength)
            | (Self::AtMostLength, Self::NotLength) => Self::Below,
            (Self::None, limit) | (limit, Self::None) => limit,
            (Self::NotLength, Self::NotLength) => Self::NotLength,
            (Self::AtMostLength, Self::AtMostLength) => Self::AtMostLength,
        }
    }

    /// What is known if one of them holds.
    pub(crate) fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Below, limit) | (limit, Self::Below) => limit,
            (Self::NotLength, Self::NotLength) => Self::NotLength,
            (Self::AtMostLength, Self::AtMostLength) => Self::AtMostLength,
            (Self::None | Self::NotLength | Self::AtMostLength, _) => Self::None,
        }
    }
}

/// What is known about one number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Known {
    pub(crate) numbers: Numbers,
    pub(crate) limit: Limit,
}

impl Known {
    pub(crate) fn numbers(numbers: Numbers) -> Self {
        Self {
            numbers,
            limit: Limit::None,
        }
    }

    pub(crate) fn limit(limit: Limit) -> Self {
        Self {
            numbers: Numbers::all(),
            limit,
        }
    }
}

/// Whether the program can be at a place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Way {
    #[default]
    Open,
    /// It returned, or stopped, before it.
    Ended,
}

/// What is known about the numbers at a place in the code. A number is the same everywhere, so what
/// was found out about it stays.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    way: Way,
    known: BTreeMap<NumberId, Known>,
}

/// What is known where a value of type `Bool` is `true`, and where it is `false`. For a `Result` or
/// an `Option`, `yes` is where it is `Ok` or `Some`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Condition {
    pub(crate) yes: Facts,
    pub(crate) no: Facts,
}

impl Condition {
    pub(crate) fn flipped(self) -> Self {
        Self {
            yes: self.no,
            no: self.yes,
        }
    }

    /// `true`, so the program cannot be where it is `false`.
    pub(crate) fn always() -> Self {
        Self {
            yes: Facts::default(),
            no: Facts::ended(),
        }
    }

    /// What is known where both hold, and where one of them does not. The second one is only looked at
    /// if the first one holds.
    pub(crate) fn with(self, second: &Self) -> Self {
        let no = if self.no.is_ended() {
            self.yes.clone().and(&second.no)
        } else {
            self.no.or_both(&self.yes, &second.no)
        };
        Self {
            yes: self.yes.and(&second.yes),
            no,
        }
    }
}

impl Facts {
    /// Those of a place that the program never gets to.
    pub(crate) fn ended() -> Self {
        Self {
            way: Way::Ended,
            known: BTreeMap::new(),
        }
    }

    pub(crate) fn is_ended(&self) -> bool {
        self.way == Way::Ended
    }

    pub(crate) fn end(&mut self) {
        *self = Self::ended();
    }

    pub(crate) fn get(&self, number: NumberId) -> Option<&Known> {
        self.known.get(&number)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (NumberId, &Known)> {
        self.known.iter().map(|(number, known)| (*number, known))
    }

    /// Adds what is known about a number.
    pub(crate) fn learn(&mut self, number: NumberId, more: &Known) {
        let known = self.known.entry(number);
        let known = known.or_insert_with(|| Known::numbers(Numbers::all()));
        known.numbers = known.numbers.and(&more.numbers);
        known.limit = known.limit.and(more.limit);
    }

    /// What is known if both hold.
    #[must_use]
    pub(crate) fn and(mut self, other: &Self) -> Self {
        if other.is_ended() {
            return Self::ended();
        }
        if !self.is_ended() {
            for (number, known) in other.iter() {
                self.learn(number, known);
            }
        }
        self
    }

    /// The same as `self.or(&one.and(other))`, without a copy of all that is known in `one`.
    fn or_both(self, one: &Self, other: &Self) -> Self {
        if one.is_ended() || other.is_ended() {
            return self;
        }
        let mut both = Self::default();
        for number in self.known.keys() {
            let known = [one, other]
                .into_iter()
                .filter_map(|facts| facts.get(*number));
            for known in known {
                both.learn(*number, known);
            }
        }
        self.or(&both)
    }

    /// What is known where the ways from two places meet.
    #[must_use]
    pub(crate) fn or(self, other: &Self) -> Self {
        if self.is_ended() {
            return other.clone();
        }
        if other.is_ended() {
            return self;
        }
        let known = self.known.into_iter().filter_map(|(number, known)| {
            let other = other.get(number)?;
            let known = Known {
                numbers: known.numbers.or(&other.numbers),
                limit: known.limit.or(other.limit),
            };
            Some((number, known))
        });
        Self {
            way: Way::Open,
            known: known.collect(),
        }
    }
}
