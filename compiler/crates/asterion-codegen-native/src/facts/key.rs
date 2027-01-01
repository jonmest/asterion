//! The facts that a function has about its values and locals at one place.

use std::collections::BTreeSet;

use asterion_abi::NumberType;
use asterion_mir::{Comparison, LocalId};

use super::bounds::{Bound, CalculationSource, FormNode};
use super::interval::{Interval, canonical, interpret, range_of};
use super::relations::Relations;
use asterion_mir::Shared;

/// Which value a local holds now. A copy shares the key of the local it copied, and a `Set` gives
/// its local the key of the source, so old facts stay attached to the values that still hold them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ValueKey(pub(crate) usize);

/// Whether a condition is assumed to hold or to fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Truth {
    Holds,
    Fails,
}

impl Truth {
    pub(crate) fn flip(self) -> Self {
        match self {
            Truth::Holds => Truth::Fails,
            Truth::Fails => Truth::Holds,
        }
    }
}

/// How a key computes a truth value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TruthSource {
    Number {
        operator: Comparison,
        number: NumberType,
        left: ValueKey,
        right: ValueKey,
    },
    Not(ValueKey),
    Word {
        operator: Comparison,
        left: ValueKey,
        right: ValueKey,
    },
}

/// A range under one number type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KnownRange {
    pub(crate) number: NumberType,
    pub(crate) interval: Interval,
}

/// What is known about one value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct KeyInfo {
    /// Its exact word, if it is a constant.
    pub(super) constant: Option<u64>,
    /// A range under one number type.
    pub(super) range: Option<KnownRange>,
    /// How it computes a truth value, if it is a comparison or its negation.
    pub(super) truth: Option<TruthSource>,
    /// The key of its length, if it is an array.
    pub(super) length: Option<ValueKey>,
    /// How it calculates its number, if it is a sum, difference, or product.
    pub(super) calculation: Option<CalculationSource>,
    /// A lower bound that a comparison proved, for a loop to widen to.
    pub(super) lower: Option<Bound>,
    /// An upper bound that a comparison proved, for a loop to widen to.
    pub(super) upper: Option<Bound>,
    /// The comparisons that hold between it and values that were made before it.
    pub(super) relations: Relations,
}

impl KeyInfo {
    pub(super) fn length(&self) -> Option<ValueKey> {
        self.length
    }

    /// What this and another one know of the same value on two ways.
    fn known_to_both(&self, other: &Self) -> Self {
        let mut both = KeyInfo {
            length: self.length.filter(|_| self.length == other.length),
            relations: self.relations.known_to_both(&other.relations),
            ..KeyInfo::default()
        };
        if (self.constant, self.range, self.truth) == (other.constant, other.range, other.truth) {
            both.constant = self.constant;
            both.range = self.range;
            both.truth = self.truth;
        }
        if self.calculation == other.calculation {
            both.calculation = self.calculation;
        }
        if self.lower == other.lower {
            both.lower = self.lower;
        }
        if self.upper == other.upper {
            both.upper = self.upper;
        }
        both
    }

    pub(super) fn truth(&self) -> Option<TruthSource> {
        self.truth
    }
}

/// The local keys and value facts at one place in a function.
#[derive(Debug, Clone)]
pub(crate) struct Facts {
    pub(super) locals: Shared<ValueKey>,
    /// What is known about each key. Nothing is known about the keys after its end.
    pub(super) info: Shared<KeyInfo>,
    /// The calculations made last, to share their facts when they are made again.
    pub(super) recent: Option<std::rc::Rc<FormNode>>,
    pub(crate) next: usize,
}

impl Facts {
    pub(crate) fn new(locals: usize) -> Self {
        let mut facts = Facts {
            locals: Shared::default(),
            info: Shared::default(),
            recent: None,
            next: 0,
        };
        for _ in 0..locals {
            let key = facts.fresh_key();
            facts.locals.push(key);
        }
        facts
    }

    pub(crate) fn fresh_key(&mut self) -> ValueKey {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        self.info.grow(id, &KeyInfo::default());
        self.info.push(KeyInfo::default());
        ValueKey(id)
    }

    pub(crate) fn ensure_next(&mut self, next: usize) {
        self.next = self.next.max(next);
    }

    pub(crate) fn key_of(&self, local: LocalId) -> Option<ValueKey> {
        let index = usize::try_from(local.0).ok()?;
        self.locals.get(index).copied()
    }

    pub(crate) fn set_local(&mut self, local: LocalId, key: ValueKey) {
        let Some(index) = usize::try_from(local.0).ok() else {
            return;
        };
        if let Some(slot) = self.locals.get_mut(index) {
            *slot = key;
        }
    }

    fn info_mut(&mut self, key: ValueKey) -> Option<&mut KeyInfo> {
        self.info.get_mut(key.0)
    }

    pub(crate) fn set_constant(&mut self, key: ValueKey, raw: u64) {
        if let Some(info) = self.info_mut(key) {
            info.constant = Some(raw);
        }
    }

    pub(crate) fn set_truth(&mut self, key: ValueKey, truth: Option<TruthSource>) {
        if let Some(info) = self.info_mut(key) {
            info.truth = truth;
        }
    }

    pub(crate) fn interval(&self, key: ValueKey, number: NumberType) -> Option<Interval> {
        let full = range_of(number)?;
        let Some(info) = self.info.get(key.0) else {
            return Some(full);
        };
        let mut range = full;
        if let Some(raw) = info.constant
            && let Some(value) = interpret(number, raw)
        {
            range = super::interval::exact(value);
        }
        if let Some(known) = info.range
            && known.number == number
        {
            range = range.intersect(known.interval);
        }
        Some(range)
    }

    pub(crate) fn set_interval(&mut self, key: ValueKey, number: NumberType, range: Interval) {
        if let Some(info) = self.info_mut(key) {
            let next = match info.range {
                Some(known) if known.number == number => known.interval.intersect(range),
                Some(_) | None => range,
            };
            info.range = Some(KnownRange {
                number,
                interval: next,
            });
        }
    }

    pub(crate) fn record_range(
        &mut self,
        key: ValueKey,
        number: NumberType,
        range: Option<Interval>,
    ) {
        let Some(range) = range.filter(|range| !range.is_empty()) else {
            return;
        };
        let Some(full) = range_of(number) else {
            return;
        };
        let clipped = range.intersect(full);
        if clipped.is_empty() {
            return;
        }
        if clipped.low == clipped.high
            && let Some(raw) = canonical(number, clipped.low)
        {
            self.set_constant(key, raw);
        }
        self.set_interval(key, number, clipped);
    }

    /// The key of the length of the array with this value key, made once.
    pub(crate) fn length_key(&mut self, array: ValueKey) -> ValueKey {
        if let Some(key) = self.info.get(array.0).and_then(KeyInfo::length) {
            return key;
        }
        let key = self.fresh_key();
        if let Some(info) = self.info_mut(array) {
            info.length = Some(key);
        }
        key
    }

    /// Forgets the cached length of an array that changes in place, and what followed from it.
    pub(crate) fn changed_array(&mut self, array: ValueKey) {
        let has_length = self.info.get(array.0).and_then(KeyInfo::length).is_some();
        if has_length && let Some(info) = self.info_mut(array) {
            info.length = None;
        }
    }

    /// The range of a shift count: its own recorded type, or the 64-bit word that the check reads
    /// when no type was recorded.
    pub(crate) fn shift_count(&self, key: ValueKey) -> Option<Interval> {
        let info = self.info.get(key.0)?;
        let constant = info.constant.map(|raw| Interval {
            low: i128::from(raw),
            high: i128::from(raw),
        });
        match (constant, info.range) {
            (Some(raw), Some(known)) => Some(raw.intersect(known.interval)),
            (Some(raw), None) => Some(raw),
            (None, Some(known)) => Some(known.interval),
            (None, None) => None,
        }
    }

    /// The truth of a comparison when the facts already prove it, or `None`.
    pub(crate) fn comparison_truth(
        &self,
        operator: Comparison,
        number: NumberType,
        left: ValueKey,
        right: ValueKey,
    ) -> Option<Truth> {
        if left == right {
            return Some(match operator {
                Comparison::Equal | Comparison::LessOrEqual | Comparison::GreaterOrEqual => {
                    Truth::Holds
                }
                Comparison::NotEqual | Comparison::Less | Comparison::Greater => Truth::Fails,
            });
        }
        let relations = self.info.get(left.max(right).0);
        let relations = relations.map(|info| &info.relations);
        if let Some(truth) =
            relations.and_then(|known| known.truth(operator, number.code(), left, right))
        {
            return Some(truth);
        }
        let a = self.interval(left, number)?;
        let b = self.interval(right, number)?;
        super::interval::comparison_truth(operator, a, b)
    }

    pub(crate) fn forget(&mut self, assigned: &BTreeSet<LocalId>) {
        for local in assigned {
            let key = self.fresh_key();
            self.set_local(*local, key);
        }
    }

    pub(crate) fn assume(&mut self, condition: LocalId, truth: Truth) {
        let Some(key) = self.key_of(condition) else {
            return;
        };
        self.assume_key(key, truth);
    }

    fn assume_key(&mut self, key: ValueKey, truth: Truth) {
        let source = self.info.get(key.0).and_then(|info| info.truth);
        match source {
            None => {}
            Some(TruthSource::Number {
                operator,
                number,
                left,
                right,
            }) => {
                let operator = match truth {
                    Truth::Holds => operator,
                    Truth::Fails => super::interval::opposite(operator),
                };
                // The value that was made last has it, so that it is gone with that one.
                if let Some(info) = self.info_mut(left.max(right)) {
                    info.relations.insert(operator, number.code(), left, right);
                }
                self.constrain(operator, number, left, right);
            }
            Some(TruthSource::Not(inner)) => self.assume_key(inner, truth.flip()),
            Some(TruthSource::Word {
                operator,
                left,
                right,
            }) => self.assume_word(operator, left, right, truth),
        }
    }

    fn assume_word(&mut self, operator: Comparison, left: ValueKey, right: ValueKey, truth: Truth) {
        let comparison = match truth {
            Truth::Holds => operator,
            Truth::Fails => super::interval::opposite(operator),
        };
        let equality = match comparison {
            Comparison::Equal => Truth::Holds,
            Comparison::NotEqual => Truth::Fails,
            Comparison::Less
            | Comparison::LessOrEqual
            | Comparison::Greater
            | Comparison::GreaterOrEqual => return,
        };
        if let Some(fixed) = self.boolean_constant(right) {
            let needed = if equality == Truth::Holds {
                fixed
            } else {
                fixed.flip()
            };
            self.assume_key(left, needed);
        }
        if let Some(fixed) = self.boolean_constant(left) {
            let needed = if equality == Truth::Holds {
                fixed
            } else {
                fixed.flip()
            };
            self.assume_key(right, needed);
        }
    }

    fn boolean_constant(&self, key: ValueKey) -> Option<Truth> {
        let raw = self.info.get(key.0)?.constant?;
        match raw {
            0 => Some(Truth::Fails),
            1 => Some(Truth::Holds),
            _ => None,
        }
    }

    fn constrain(
        &mut self,
        operator: Comparison,
        number: NumberType,
        left: ValueKey,
        right: ValueKey,
    ) {
        let Some(a) = self.interval(left, number) else {
            return;
        };
        let Some(b) = self.interval(right, number) else {
            return;
        };
        let both = a.intersect(b);
        let (new_left, new_right) = match operator {
            Comparison::Equal => (both, both),
            Comparison::NotEqual => (a, b),
            Comparison::Less => (
                Interval {
                    low: a.low,
                    high: a.high.min(b.high - 1),
                },
                Interval {
                    low: b.low.max(a.low + 1),
                    high: b.high,
                },
            ),
            Comparison::LessOrEqual => (
                Interval {
                    low: a.low,
                    high: a.high.min(b.high),
                },
                Interval {
                    low: b.low.max(a.low),
                    high: b.high,
                },
            ),
            Comparison::Greater => (
                Interval {
                    low: a.low.max(b.low + 1),
                    high: a.high,
                },
                Interval {
                    low: b.low,
                    high: b.high.min(a.high - 1),
                },
            ),
            Comparison::GreaterOrEqual => (
                Interval {
                    low: a.low.max(b.low),
                    high: a.high,
                },
                Interval {
                    low: b.low,
                    high: b.high.min(a.high),
                },
            ),
        };
        self.add_constraint_bounds(operator, number, left, right);
        self.set_interval(left, number, new_left);
        self.set_interval(right, number, new_right);
        self.propagate_bounds(left, 0);
        self.propagate_bounds(right, 0);
    }

    /// What is known where several ways meet: what all of them know. `None` if no way comes there. After a
    /// `match`, thousands of them can meet.
    pub(crate) fn meet(ways: Vec<Facts>) -> Option<Facts> {
        let next = ways.iter().map(|way| way.next).max()?;
        let mut ways = ways.into_iter();
        let mut merged = ways.next()?;
        merged.ensure_next(next);
        for other in ways {
            merged.know_only(&other, next);
        }
        Some(merged)
    }

    /// Forgets what another way does not know. A local that differs gets a key of its own. All keys from
    /// `made` on were made for such locals, and nothing is known about them, so they stay.
    fn know_only(&mut self, other: &Facts, made: usize) {
        self.info.shorten(other.info.len(), &other.info);
        for position in self.info.differences_in_both(&other.info) {
            let both = self.info.get(position).zip(other.info.get(position));
            let Some(both) = both.map(|(own, other)| own.known_to_both(other)) else {
                continue;
            };
            if self.info.get(position) != Some(&both)
                && let Some(info) = self.info.get_mut(position)
            {
                *info = both;
            }
        }
        for position in self.locals.differences(&other.locals) {
            if self.locals.get(position).is_some_and(|key| key.0 >= made) {
                continue;
            }
            let key = self.fresh_key();
            if let Some(slot) = self.locals.get_mut(position) {
                *slot = key;
            }
        }
    }
}
