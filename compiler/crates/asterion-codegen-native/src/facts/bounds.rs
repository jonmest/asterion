//! The calculation of a value from smaller ones, and the bounds that a comparison gives a loop.

use std::rc::Rc;

use asterion_abi::NumberType;
use asterion_mir::Operator;

use super::interval::{Interval, interpret, range_of};
use super::key::{Facts, ValueKey};

/// How many calculations back a repeated calculation is looked for.
const RECENT: usize = 64;

/// A bound of one number type that a comparison proved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bound {
    /// The number type.
    pub(super) number: NumberType,
    /// The value that the bound names.
    pub(super) value: i128,
}

/// How one side of a calculation is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operand {
    /// A value, by its key.
    Key(ValueKey),
    /// A constant value of a number type.
    Constant(NumberType, i128),
}

impl Ord for Operand {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (self, other) {
            (Operand::Key(one), Operand::Key(other)) => one.cmp(other),
            (Operand::Key(_), Operand::Constant(..)) => std::cmp::Ordering::Less,
            (Operand::Constant(..), Operand::Key(_)) => std::cmp::Ordering::Greater,
            (Operand::Constant(one, left), Operand::Constant(other, right)) => {
                (one.code(), *left).cmp(&(other.code(), *right))
            }
        }
    }
}

impl PartialOrd for Operand {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// What a calculation does, for finding the same one again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Form {
    /// The operator.
    pub(super) operator: Operator,
    /// The number type.
    pub(super) number: NumberType,
    /// The left operand.
    pub(super) left: Operand,
    /// The right operand.
    pub(super) right: Operand,
}

/// How a key calculates its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CalculationSource {
    /// The operator.
    pub(super) operator: Operator,
    /// The number type.
    pub(super) number: NumberType,
    /// The left operand's key.
    pub(super) left: ValueKey,
    /// The right operand's key.
    pub(super) right: ValueKey,
}

/// One calculation that was made, with the key that holds its value.
#[derive(Debug, Clone)]
pub(super) struct FormNode {
    /// The calculation.
    pub(super) form: Form,
    /// Its key.
    pub(super) key: ValueKey,
    /// The calculation before it.
    pub(super) next: Option<Rc<FormNode>>,
}

impl Facts {
    /// The key of a calculation that was made before, or a new one.
    pub(super) fn arithmetic_key(
        &mut self,
        operator: Operator,
        number: NumberType,
        left: ValueKey,
        right: ValueKey,
    ) -> ValueKey {
        let form = self.form(operator, number, left, right);
        if let Some(key) = self.cached_form(form) {
            self.set_calculation(
                key,
                CalculationSource {
                    operator,
                    number,
                    left,
                    right,
                },
            );
            self.derive_bounds(key);
            return key;
        }
        let key = self.fresh_key();
        self.set_calculation(
            key,
            CalculationSource {
                operator,
                number,
                left,
                right,
            },
        );
        self.remember_form(form, key);
        self.derive_bounds(key);
        key
    }

    /// The form of a calculation, with constant operands and the sides of a sum in a fixed order.
    fn form(
        &self,
        operator: Operator,
        number: NumberType,
        left: ValueKey,
        right: ValueKey,
    ) -> Form {
        let left = self.operand(left, number);
        let right = self.operand(right, number);
        let (left, right) = match operator {
            Operator::Add | Operator::Multiply if left > right => (right, left),
            Operator::Add | Operator::Subtract | Operator::Multiply => (left, right),
            Operator::Divide | Operator::Remainder => (left, right),
        };
        Form {
            operator,
            number,
            left,
            right,
        }
    }

    /// An operand, by its constant value if it has one.
    fn operand(&self, key: ValueKey, number: NumberType) -> Operand {
        if let Some(raw) = self.info.get(key.0).and_then(|info| info.constant)
            && let Some(value) = interpret(number, raw)
        {
            return Operand::Constant(number, value);
        }
        Operand::Key(key)
    }

    /// The key of a calculation that was made before and whose facts still exist.
    fn cached_form(&self, form: Form) -> Option<ValueKey> {
        let mut node = self.recent.as_deref();
        let mut seen = 0;
        while let Some(now) = node {
            if seen >= RECENT {
                break;
            }
            if now.form == form
                && self
                    .info
                    .get(now.key.0)
                    .is_some_and(|info| info.calculation.is_some())
            {
                return Some(now.key);
            }
            node = now.next.as_deref();
            seen += 1;
        }
        None
    }

    /// Notes a calculation, so that the same calculation shares its facts.
    fn remember_form(&mut self, form: Form, key: ValueKey) {
        let next = self.recent.clone();
        self.recent = Some(Rc::new(FormNode { form, key, next }));
    }

    /// What a key calculates, if it is a sum, difference, or product.
    pub(super) fn set_calculation(&mut self, key: ValueKey, source: CalculationSource) {
        if let Some(info) = self.info.get_mut(key.0)
            && info.calculation.is_none()
        {
            info.calculation = Some(source);
        }
    }

    /// Adds a lower bound for a key.
    pub(super) fn add_lower_bound(
        &mut self,
        key: ValueKey,
        number: NumberType,
        value: i128,
    ) -> bool {
        self.put_bound(key, number, value, false)
    }

    /// Adds an upper bound for a key.
    pub(super) fn add_upper_bound(
        &mut self,
        key: ValueKey,
        number: NumberType,
        value: i128,
    ) -> bool {
        self.put_bound(key, number, value, true)
    }

    fn put_bound(&mut self, key: ValueKey, number: NumberType, value: i128, upper: bool) -> bool {
        let Some(full) = range_of(number) else {
            return false;
        };
        let value = value.clamp(full.low, full.high);
        let Some(info) = self.info.get_mut(key.0) else {
            return false;
        };
        let bound = Bound { number, value };
        let slot = if upper {
            &mut info.upper
        } else {
            &mut info.lower
        };
        match slot {
            Some(old) if old.number == number => {
                let next = if upper {
                    old.value.max(value)
                } else {
                    old.value.min(value)
                };
                if next == old.value {
                    return false;
                }
                old.value = next;
                true
            }
            Some(_) | None => {
                *slot = Some(bound);
                true
            }
        }
    }

    /// The facts of a number stored in a key, without a bound from a comparison.
    pub(super) fn interval_of(info: &super::key::KeyInfo, number: NumberType) -> Option<Interval> {
        let full = range_of(number)?;
        let mut range = full;
        if let Some(raw) = info.constant
            && let Some(value) = interpret(number, raw)
        {
            range = super::interval::exact(value).intersect(full);
        }
        if let Some(known) = info.range
            && known.number == number
        {
            range = range.intersect(known.interval);
        }
        Some(range)
    }

    /// Adds the bounds that a comparison gives to both sides, before it constrains their intervals.
    pub(super) fn add_constraint_bounds(
        &mut self,
        operator: asterion_mir::Comparison,
        number: NumberType,
        left: ValueKey,
        right: ValueKey,
    ) {
        use asterion_mir::Comparison;
        let Some(a) = self.interval(left, number) else {
            return;
        };
        let Some(b) = self.interval(right, number) else {
            return;
        };
        match operator {
            Comparison::Less => {
                self.add_upper_bound(left, number, b.high - 1);
                self.add_lower_bound(right, number, a.low + 1);
            }
            Comparison::LessOrEqual => {
                self.add_upper_bound(left, number, b.high);
                self.add_lower_bound(right, number, a.low);
            }
            Comparison::Greater => {
                self.add_lower_bound(left, number, b.low + 1);
                self.add_upper_bound(right, number, a.high - 1);
            }
            Comparison::GreaterOrEqual => {
                self.add_lower_bound(left, number, b.low);
                self.add_upper_bound(right, number, a.high);
            }
            Comparison::Equal => {
                self.add_lower_bound(left, number, b.low);
                self.add_upper_bound(left, number, b.high);
                self.add_lower_bound(right, number, a.low);
                self.add_upper_bound(right, number, a.high);
            }
            Comparison::NotEqual => {}
        }
    }

    /// Adds bounds to the operands of a calculation from the bounds of its result, or the other way.
    pub(super) fn derive_bounds(&mut self, key: ValueKey) {
        let Some(source) = self.info.get(key.0).and_then(|info| info.calculation) else {
            return;
        };
        let (lower, upper) = self.result_bounds(key, source.number);
        if let Some(value) = lower {
            self.add_lower_bound(key, source.number, value);
        }
        if let Some(value) = upper {
            self.add_upper_bound(key, source.number, value);
        }
        self.propagate_bounds(key, 0);
    }

    fn result_bounds(&self, key: ValueKey, number: NumberType) -> (Option<i128>, Option<i128>) {
        let Some(source) = self.info.get(key.0).and_then(|info| info.calculation) else {
            return (None, None);
        };
        let (left_low, left_high) = self.operand_bounds(source.left, number);
        let (right_low, right_high) = self.operand_bounds(source.right, number);
        let full = range_of(number);
        let clip = |value: i128| -> Option<i128> {
            let full = full?;
            Some(value.clamp(full.low, full.high))
        };
        let pair = match source.operator {
            Operator::Add => (
                left_low.zip(right_low).and_then(|(a, b)| a.checked_add(b)),
                left_high
                    .zip(right_high)
                    .and_then(|(a, b)| a.checked_add(b)),
            ),
            Operator::Subtract => (
                left_low.zip(right_high).and_then(|(a, b)| a.checked_sub(b)),
                left_high.zip(right_low).and_then(|(a, b)| a.checked_sub(b)),
            ),
            Operator::Multiply | Operator::Divide | Operator::Remainder => (None, None),
        };
        (pair.0.and_then(clip), pair.1.and_then(clip))
    }

    fn operand_bounds(&self, key: ValueKey, number: NumberType) -> (Option<i128>, Option<i128>) {
        let Some(info) = self.info.get(key.0) else {
            return (None, None);
        };
        if let Some(raw) = info.constant
            && let Some(value) = interpret(number, raw)
        {
            return (Some(value), Some(value));
        }
        let lower = info
            .lower
            .filter(|bound| bound.number == number)
            .map(|bound| bound.value);
        let upper = info
            .upper
            .filter(|bound| bound.number == number)
            .map(|bound| bound.value);
        (lower, upper)
    }

    /// Moves the bounds of a calculation back to its operands, one constant at a time.
    pub(super) fn propagate_bounds(&mut self, key: ValueKey, depth: u32) {
        if depth > 8 {
            return;
        }
        let Some(source) = self.info.get(key.0).and_then(|info| info.calculation) else {
            return;
        };
        let info = self.info.get(key.0).cloned().unwrap_or_default();
        let number = source.number;
        let lower = info
            .lower
            .filter(|bound| bound.number == number)
            .map(|bound| bound.value);
        let upper = info
            .upper
            .filter(|bound| bound.number == number)
            .map(|bound| bound.value);
        let changed = match source.operator {
            Operator::Add => self.move_add_bounds(source, lower, upper),
            Operator::Subtract => self.move_subtract_bounds(source, lower, upper),
            Operator::Multiply | Operator::Divide | Operator::Remainder => Vec::new(),
        };
        for operand in changed {
            self.propagate_bounds(operand, depth + 1);
        }
    }

    fn move_add_bounds(
        &mut self,
        source: CalculationSource,
        lower: Option<i128>,
        upper: Option<i128>,
    ) -> Vec<ValueKey> {
        let number = source.number;
        let left = self.constant_of(source.left, number);
        let right = self.constant_of(source.right, number);
        let mut changed = Vec::new();
        if let Some(constant) = right {
            if self.tighten_bounds(
                source.left,
                number,
                lower.and_then(|value| value.checked_sub(constant)),
                upper.and_then(|value| value.checked_sub(constant)),
            ) {
                changed.push(source.left);
            }
        }
        if let Some(constant) = left {
            if self.tighten_bounds(
                source.right,
                number,
                lower.and_then(|value| value.checked_sub(constant)),
                upper.and_then(|value| value.checked_sub(constant)),
            ) {
                changed.push(source.right);
            }
        }
        changed
    }

    fn move_subtract_bounds(
        &mut self,
        source: CalculationSource,
        lower: Option<i128>,
        upper: Option<i128>,
    ) -> Vec<ValueKey> {
        let number = source.number;
        let left = self.constant_of(source.left, number);
        let right = self.constant_of(source.right, number);
        let mut changed = Vec::new();
        if let Some(constant) = right {
            if self.tighten_bounds(
                source.left,
                number,
                lower.and_then(|value| value.checked_add(constant)),
                upper.and_then(|value| value.checked_add(constant)),
            ) {
                changed.push(source.left);
            }
        }
        if let Some(constant) = left {
            let low = lower.and_then(|value| constant.checked_sub(value));
            let high = upper.and_then(|value| constant.checked_sub(value));
            if self.tighten_bounds(source.right, number, high, low) {
                changed.push(source.right);
            }
        }
        changed
    }

    fn tighten_bounds(
        &mut self,
        key: ValueKey,
        number: NumberType,
        lower: Option<i128>,
        upper: Option<i128>,
    ) -> bool {
        let mut changed = false;
        if let Some(value) = lower {
            changed |= self.add_lower_bound(key, number, value);
        }
        if let Some(value) = upper {
            changed |= self.add_upper_bound(key, number, value);
        }
        changed
    }

    fn constant_of(&self, key: ValueKey, number: NumberType) -> Option<i128> {
        let raw = self.info.get(key.0)?.constant?;
        interpret(number, raw)
    }
}
