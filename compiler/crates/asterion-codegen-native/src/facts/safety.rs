//! What the code generator may leave out for a value that a `Let` defines.

use std::collections::BTreeMap;

use asterion_mir::LocalId;

use super::key::Truth;

/// What the code generator may leave out for a value that a `Let` defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct SafetyEntry {
    bits: u8,
    known: Option<Truth>,
    divisor: Option<i128>,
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
            divisor: None,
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

    /// The divisor is this number, which is not zero.
    pub(crate) fn mark_divisor_value(mut self, divisor: i128) -> Self {
        self.divisor = Some(divisor);
        self
    }

    /// The divisor, if the facts know its exact value.
    pub(crate) fn divisor_value(self) -> Option<i128> {
        self.divisor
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
                (Some(_) | None, Some(_) | None) => None,
            },
            divisor: match (self.divisor, other.divisor) {
                (Some(one), Some(other)) if one == other => Some(one),
                (Some(_) | None, Some(_) | None) => None,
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
        safety.record(LocalId(3), SafetyEntry::none().mark_divisor_value(7));
        safety.record(LocalId(3), SafetyEntry::none().mark_divisor_value(7));
        assert_eq!(safety.of(LocalId(3)).divisor_value(), Some(7));
        safety.record(LocalId(3), SafetyEntry::none().mark_divisor_value(9));
        assert_eq!(safety.of(LocalId(3)).divisor_value(), None);
    }
}
