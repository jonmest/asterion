//! The facts that a function has about its values and locals at one place.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::NumberType;
use asterion_mir::{Comparison, LocalId};

use super::interval::{Interval, canonical, interpret, range_of};
use super::relations::Relations;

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

/// What is known about one value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct KeyInfo {
    /// Its exact word, if it is a constant.
    constant: Option<u64>,
    /// A range under one number type.
    range: Option<(NumberType, Interval)>,
    /// How it computes a truth value, if it is a comparison or its negation.
    truth: Option<TruthSource>,
}

/// The local keys and value facts at one place in a function.
#[derive(Debug, Clone)]
pub(crate) struct Facts {
    pub(crate) locals: Vec<ValueKey>,
    pub(crate) info: Vec<KeyInfo>,
    pub(crate) next: usize,
    /// The key of the length of each array value key.
    pub(crate) lengths: BTreeMap<ValueKey, ValueKey>,
    /// The comparisons that hold between value keys.
    pub(crate) relations: Relations,
}

impl Facts {
    pub(crate) fn new(locals: usize) -> Self {
        let mut facts = Facts {
            locals: Vec::with_capacity(locals),
            info: Vec::new(),
            next: 0,
            lengths: BTreeMap::new(),
            relations: Relations::default(),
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
        if self.info.len() < id {
            self.info.resize(id, KeyInfo::default());
        }
        self.info.push(KeyInfo::default());
        ValueKey(id)
    }

    pub(crate) fn ensure_next(&mut self, next: usize) {
        if self.info.len() < next {
            self.info.resize(next, KeyInfo::default());
        }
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
        if let Some((stored, other)) = info.range
            && stored == number
        {
            range = range.intersect(other);
        }
        Some(range)
    }

    pub(crate) fn set_interval(&mut self, key: ValueKey, number: NumberType, range: Interval) {
        if let Some(info) = self.info_mut(key) {
            let next = match info.range {
                Some((stored, old)) if stored == number => old.intersect(range),
                Some(_) | None => range,
            };
            info.range = Some((number, next));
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
        if range.low == range.high {
            if let Some(raw) = canonical(number, range.low) {
                self.set_constant(key, raw);
            }
            return;
        }
        let Some(full) = range_of(number) else {
            return;
        };
        let clipped = range.intersect(full);
        if !clipped.is_empty() {
            self.set_interval(key, number, clipped);
        }
    }

    /// The key of the length of the array with this value key, made once.
    pub(crate) fn length_key(&mut self, array: ValueKey) -> ValueKey {
        if let Some(key) = self.lengths.get(&array) {
            return *key;
        }
        let key = self.fresh_key();
        self.lengths.insert(array, key);
        key
    }

    /// Forgets the cached length of an array that changes in place, and what followed from it.
    pub(crate) fn changed_array(&mut self, array: ValueKey) {
        let mut keys = BTreeSet::new();
        keys.insert(array);
        if let Some(length) = self.lengths.remove(&array) {
            keys.insert(length);
        }
        self.relations.forget(&keys);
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
            (Some(raw), Some((_, range))) => Some(raw.intersect(range)),
            (Some(raw), None) => Some(raw),
            (None, Some((_, range))) => Some(range),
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
        if let Some(truth) = self.relations.truth(operator, number.code(), left, right) {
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
                self.relations.insert(operator, number.code(), left, right);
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
        self.set_interval(left, number, new_left);
        self.set_interval(right, number, new_right);
    }

    pub(crate) fn merge(left: &Facts, right: &Facts) -> Facts {
        let length = left.info.len().max(right.info.len());
        let mut merged = Facts {
            locals: left.locals.clone(),
            info: Vec::with_capacity(length),
            next: left.next.max(right.next),
            lengths: super::relations::shared_lengths(&left.lengths, &right.lengths),
            relations: left.relations.merge(&right.relations),
        };
        for position in 0..length {
            let info = match (left.info.get(position), right.info.get(position)) {
                (Some(a), Some(b)) if a == b => a.clone(),
                (Some(_) | None, Some(_) | None) => KeyInfo::default(),
            };
            merged.info.push(info);
        }
        for position in 0..merged.locals.len() {
            let (Some(a), Some(b)) = (left.locals.get(position), right.locals.get(position)) else {
                continue;
            };
            if a != b {
                let key = merged.fresh_key();
                if let Some(slot) = merged.locals.get_mut(position) {
                    *slot = key;
                }
            }
        }
        merged
    }
}
