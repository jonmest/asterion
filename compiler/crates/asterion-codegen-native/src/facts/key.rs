//! The facts that a function has about its values and locals at one place.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::NumberType;
use asterion_mir::{Comparison, LocalId};

use super::interval::{Interval, canonical, interpret, range_of};
use super::relations::Relations;

/// What the code generator may leave out for a value that a `Let` defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct SafetyEntry {
    bits: u8,
    known: Option<Truth>,
}

impl SafetyEntry {
    const OVERFLOW: u8 = 1;
    const DIVISOR: u8 = 2;
    const SHIFT: u8 = 4;

    /// No check can be left out.
    pub(crate) fn none() -> Self {
        SafetyEntry {
            bits: 0,
            known: None,
        }
    }

    /// The value of a comparison is always this truth.
    pub(crate) fn mark_known(mut self, truth: Truth) -> Self {
        self.known = Some(truth);
        self
    }

    /// Whether the value of a comparison is always known.
    pub(crate) fn known(self) -> Option<Truth> {
        self.known
    }

    /// The overflow or division-overflow check cannot fail.
    pub(crate) fn mark_overflow(mut self) -> Self {
        self.bits |= Self::OVERFLOW;
        self
    }

    /// A divisor is not zero.
    pub(crate) fn mark_divisor(mut self) -> Self {
        self.bits |= Self::DIVISOR;
        self
    }

    /// A shift count is less than the width of the type.
    pub(crate) fn mark_shift(mut self) -> Self {
        self.bits |= Self::SHIFT;
        self
    }

    /// The overflow or division-overflow check cannot fail.
    pub(crate) fn overflow_safe(self) -> bool {
        self.bits & Self::OVERFLOW != 0
    }

    /// A divisor is not zero.
    pub(crate) fn divisor_nonzero(self) -> bool {
        self.bits & Self::DIVISOR != 0
    }

    /// A shift count is less than the width of the type.
    pub(crate) fn shift_safe(self) -> bool {
        self.bits & Self::SHIFT != 0
    }

    /// Keeps only what both entries prove safe.
    pub(crate) fn intersection(self, other: Self) -> Self {
        SafetyEntry {
            bits: self.bits & other.bits,
            known: match (self.known, other.known) {
                (Some(one), Some(other)) if one == other => Some(one),
                (Some(_), Some(_) | None) | (None, Some(_) | None) => None,
            },
        }
    }
}

/// The facts of one function, by the local that a `Let` defines.
#[derive(Debug, Clone, Default)]
pub(crate) struct Safety {
    entries: BTreeMap<LocalId, SafetyEntry>,
}

impl Safety {
    /// What can be left out for `local`, or nothing if it is not a checked operation.
    pub(crate) fn of(&self, local: LocalId) -> SafetyEntry {
        self.entries.get(&local).copied().unwrap_or_default()
    }

    /// Records a safety entry for `local`, keeping what every visit to it proves.
    pub(crate) fn record(&mut self, local: LocalId, entry: SafetyEntry) {
        let current = self.entries.entry(local).or_insert(entry);
        *current = current.intersection(entry);
    }

    /// Forgets what was true about the value of `local` before a new value goes into it.
    pub(crate) fn clear(&mut self, local: LocalId) {
        self.entries.remove(&local);
    }
}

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

#[cfg(test)]
mod tests {
    use asterion_mir::LocalId;

    use super::{Safety, SafetyEntry, Truth};

    // [TYP-43]
    #[test]
    fn merging_safety_entries_keeps_only_what_both_prove() {
        let mut safety = Safety::default();
        let all = SafetyEntry::none()
            .mark_overflow()
            .mark_divisor()
            .mark_shift();
        safety.record(LocalId(0), all);
        assert!(safety.of(LocalId(0)).overflow_safe());
        assert!(safety.of(LocalId(0)).divisor_nonzero());
        assert!(safety.of(LocalId(0)).shift_safe());
        safety.record(LocalId(0), SafetyEntry::none().mark_overflow());
        assert!(safety.of(LocalId(0)).overflow_safe());
        assert!(!safety.of(LocalId(0)).divisor_nonzero());
        assert!(!safety.of(LocalId(0)).shift_safe());
        let holds = SafetyEntry::none().mark_known(Truth::Holds);
        safety.record(LocalId(1), holds);
        assert_eq!(safety.of(LocalId(1)).known(), Some(Truth::Holds));
        safety.record(LocalId(1), SafetyEntry::none().mark_known(Truth::Fails));
        assert_eq!(safety.of(LocalId(1)).known(), None);
        safety.record(LocalId(2), holds);
        safety.record(LocalId(2), holds);
        assert_eq!(safety.of(LocalId(2)).known(), Some(Truth::Holds));
    }
}
