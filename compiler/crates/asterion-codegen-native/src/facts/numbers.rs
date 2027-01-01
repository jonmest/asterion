//! What a value that calculates with numbers tells the facts pass.

use asterion_abi::NumberType;
use asterion_mir::{Compared, LocalId, Operator, Value};

use super::interval::{Interval, fits, negate_interval, result_interval, signed_min, whole};
use super::key::TruthSource;
use super::key::{Facts, ValueKey};
use super::safety::SafetyEntry;
use super::walk::Analysis;

/// A range that is one value.
fn exact(range: Interval) -> Option<i128> {
    (range.low == range.high).then_some(range.low)
}

/// The range of a sum, difference, or product from its two operands.
fn range_of(
    facts: &Facts,
    operator: Operator,
    number: NumberType,
    left: Option<ValueKey>,
    right: Option<ValueKey>,
) -> Option<Interval> {
    let (Some(left), Some(right)) = (left, right) else {
        return None;
    };
    let (Some(a), Some(b)) = (facts.interval(left, number), facts.interval(right, number)) else {
        return None;
    };
    result_interval(operator, a, b)
}

/// What a division can do to the checks.
fn division_of(
    facts: &Facts,
    number: NumberType,
    left_key: Option<ValueKey>,
    right_key: Option<ValueKey>,
) -> (bool, bool, Option<i128>) {
    let left = left_key.and_then(|key| facts.interval(key, number));
    let right = right_key.and_then(|key| facts.interval(key, number));
    let nonzero = right.is_some_and(|range| !range.is_empty() && !range.contains(0));
    let divisor = right.and_then(exact);
    let may_trap = match signed_min(number) {
        None => false,
        Some(min) => match (left, right) {
            (Some(a), Some(b)) => {
                !a.is_empty() && !b.is_empty() && a.contains(min) && b.contains(-1)
            }
            (Some(_) | None, None) | (None, Some(_)) => true,
        },
    };
    (!may_trap, nonzero, divisor)
}

impl Analysis {
    pub(super) fn compare(&mut self, local: LocalId, value: &Value) {
        let Value::Compare {
            operator,
            compared,
            left,
            right,
        } = value
        else {
            return;
        };
        let key = self.facts.fresh_key();
        let (left_key, right_key) = (self.facts.key_of(*left), self.facts.key_of(*right));
        let mut known = None;
        let truth = match (compared, left_key, right_key) {
            (Compared::Number(number), Some(left), Some(right)) => {
                known = self.facts.comparison_truth(*operator, *number, left, right);
                Some(TruthSource::Number {
                    operator: *operator,
                    number: *number,
                    left,
                    right,
                })
            }
            (Compared::Word, Some(left), Some(right)) => Some(TruthSource::Word {
                operator: *operator,
                left,
                right,
            }),
            (Compared::Number(_) | Compared::Word, Some(_) | None, Some(_) | None)
            | (Compared::Text, _, _) => None,
        };
        self.facts.set_truth(key, truth);
        self.facts.set_local(local, key);
        let entry = match known {
            Some(truth) => SafetyEntry::none().mark_known(truth),
            None => SafetyEntry::none(),
        };
        self.safety.record(local, entry);
    }

    pub(super) fn arithmetic(&mut self, local: LocalId, value: &Value) {
        let Value::Arithmetic {
            operator,
            number,
            left,
            right,
            unfit: _,
        } = value
        else {
            return;
        };
        let (left_key, right_key) = (self.facts.key_of(*left), self.facts.key_of(*right));
        let (overflow_safe, divisor_nonzero, divisor) = match operator {
            Operator::Add | Operator::Subtract | Operator::Multiply => {
                let range = range_of(&self.facts, *operator, *number, left_key, right_key);
                let safe = range.is_some_and(|range| fits(*number, range));
                let key = match (left_key, right_key) {
                    (Some(left), Some(right)) if whole(*number).is_some() => {
                        self.facts.arithmetic_key(*operator, *number, left, right)
                    }
                    _ => self.facts.fresh_key(),
                };
                self.facts.record_range(key, *number, range);
                self.facts.set_local(local, key);
                (safe, false, None)
            }
            Operator::Divide | Operator::Remainder => {
                let sort = division_of(&self.facts, *number, left_key, right_key);
                let key = self.facts.fresh_key();
                self.facts.set_local(local, key);
                sort
            }
        };
        let mut entry = SafetyEntry::none();
        if overflow_safe {
            entry = entry.mark_overflow();
        }
        if divisor_nonzero {
            entry = entry.mark_divisor();
        }
        if let Some(divisor) = divisor {
            entry = entry.mark_divisor_value(divisor);
        }
        self.safety.record(local, entry);
    }

    pub(super) fn negate(&mut self, local: LocalId, number: NumberType, operand: LocalId) {
        let range = self
            .facts
            .key_of(operand)
            .and_then(|key| self.facts.interval(key, number))
            .and_then(negate_interval);
        let safe = range.is_some_and(|range| fits(number, range));
        let key = self.facts.fresh_key();
        self.facts.record_range(key, number, range);
        self.facts.set_local(local, key);
        let entry = if safe {
            SafetyEntry::none().mark_overflow()
        } else {
            SafetyEntry::none()
        };
        self.safety.record(local, entry);
    }

    pub(super) fn convert(
        &mut self,
        local: LocalId,
        from: NumberType,
        to: NumberType,
        operand: LocalId,
    ) {
        let key = self.facts.fresh_key();
        if whole(from).is_some()
            && whole(to).is_some()
            && let Some(operand) = self.facts.key_of(operand)
            && let Some(range) = self.facts.interval(operand, from)
            && fits(to, range)
        {
            self.facts.record_range(key, to, Some(range));
        }
        self.facts.set_local(local, key);
    }

    pub(super) fn bits(
        &mut self,
        local: LocalId,
        operator: asterion_mir::BitOperator,
        number: NumberType,
        right: LocalId,
    ) {
        let key = self.facts.fresh_key();
        self.facts.set_local(local, key);
        let shifts = matches!(
            operator,
            asterion_mir::BitOperator::ShiftLeft | asterion_mir::BitOperator::ShiftRight
        );
        if !shifts {
            return;
        }
        let Some(bits) = whole(number).map(|shape| shape.bits) else {
            return;
        };
        let safe = self
            .facts
            .key_of(right)
            .and_then(|right| self.facts.shift_count(right))
            .is_some_and(|range| {
                !range.is_empty() && range.low >= 0 && range.high < i128::from(bits)
            });
        let entry = if safe {
            SafetyEntry::none().mark_shift()
        } else {
            SafetyEntry::none()
        };
        self.safety.record(local, entry);
    }
}
