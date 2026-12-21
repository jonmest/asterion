//! Ranges of values, the ranges of number types, and the corners of an operation.

use asterion_abi::NumberType;
use asterion_mir::{Comparison, Operator};

/// A range of values, inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Interval {
    pub(crate) low: i128,
    pub(crate) high: i128,
}

impl Interval {
    pub(crate) fn is_empty(self) -> bool {
        self.low > self.high
    }

    pub(crate) fn contains(self, value: i128) -> bool {
        self.low <= value && value <= self.high
    }

    pub(crate) fn intersect(self, other: Self) -> Self {
        Interval {
            low: self.low.max(other.low),
            high: self.high.min(other.high),
        }
    }
}

/// Sign and width of a type of whole numbers.
pub(crate) struct Whole {
    pub(crate) signed: bool,
    pub(crate) bits: u32,
}

/// Sign and width of a whole-number type, or `None` for a float.
pub(crate) fn whole(number: NumberType) -> Option<Whole> {
    let shape = match number {
        NumberType::I8 => Whole {
            signed: true,
            bits: 8,
        },
        NumberType::I16 => Whole {
            signed: true,
            bits: 16,
        },
        NumberType::I32 => Whole {
            signed: true,
            bits: 32,
        },
        NumberType::I64 => Whole {
            signed: true,
            bits: 64,
        },
        NumberType::U8 => Whole {
            signed: false,
            bits: 8,
        },
        NumberType::U16 => Whole {
            signed: false,
            bits: 16,
        },
        NumberType::U32 => Whole {
            signed: false,
            bits: 32,
        },
        NumberType::U64 => Whole {
            signed: false,
            bits: 64,
        },
        NumberType::Usize => Whole {
            signed: false,
            bits: 53,
        },
        NumberType::F32 | NumberType::F64 => return None,
    };
    Some(shape)
}

/// The values that a type holds.
pub(crate) fn range_of(number: NumberType) -> Option<Interval> {
    let range = match number {
        NumberType::I8 => Interval {
            low: i128::from(i8::MIN),
            high: i128::from(i8::MAX),
        },
        NumberType::I16 => Interval {
            low: i128::from(i16::MIN),
            high: i128::from(i16::MAX),
        },
        NumberType::I32 => Interval {
            low: i128::from(i32::MIN),
            high: i128::from(i32::MAX),
        },
        NumberType::I64 => Interval {
            low: i128::from(i64::MIN),
            high: i128::from(i64::MAX),
        },
        NumberType::U8 => Interval {
            low: 0,
            high: i128::from(u8::MAX),
        },
        NumberType::U16 => Interval {
            low: 0,
            high: i128::from(u16::MAX),
        },
        NumberType::U32 => Interval {
            low: 0,
            high: i128::from(u32::MAX),
        },
        NumberType::U64 => Interval {
            low: 0,
            high: i128::from(u64::MAX),
        },
        NumberType::Usize => Interval {
            low: 0,
            high: (1_i128 << 53) - 1,
        },
        NumberType::F32 | NumberType::F64 => return None,
    };
    Some(range)
}

/// The smallest value of a signed type.
pub(crate) fn signed_min(number: NumberType) -> Option<i128> {
    match whole(number) {
        Some(shape) if shape.signed => range_of(number).map(|range| range.low),
        Some(_) | None => None,
    }
}

/// Whether a range lies inside a type.
pub(crate) fn fits(number: NumberType, range: Interval) -> bool {
    let Some(full) = range_of(number) else {
        return false;
    };
    !range.is_empty() && full.low <= range.low && range.high <= full.high
}

/// Whether every value of one whole-number type fits in another.
pub(crate) fn always_fits(from: NumberType, to: NumberType) -> bool {
    let (Some(source), Some(target)) = (range_of(from), range_of(to)) else {
        return false;
    };
    target.low <= source.low && source.high <= target.high
}

/// The opposite of a comparison of total orders.
pub(crate) fn opposite(operator: Comparison) -> Comparison {
    match operator {
        Comparison::Equal => Comparison::NotEqual,
        Comparison::NotEqual => Comparison::Equal,
        Comparison::Less => Comparison::GreaterOrEqual,
        Comparison::LessOrEqual => Comparison::Greater,
        Comparison::Greater => Comparison::LessOrEqual,
        Comparison::GreaterOrEqual => Comparison::Less,
    }
}

/// The range of a result of `+`, `-`, or `*`, if neither input is empty and its corners fit in
/// 128 bits.
pub(crate) fn result_interval(operator: Operator, a: Interval, b: Interval) -> Option<Interval> {
    if a.is_empty() || b.is_empty() {
        return None;
    }
    match operator {
        Operator::Add => Some(Interval {
            low: a.low.checked_add(b.low)?,
            high: a.high.checked_add(b.high)?,
        }),
        Operator::Subtract => Some(Interval {
            low: a.low.checked_sub(b.high)?,
            high: a.high.checked_sub(b.low)?,
        }),
        Operator::Multiply => {
            let first = a.low.checked_mul(b.low)?;
            let second = a.low.checked_mul(b.high)?;
            let third = a.high.checked_mul(b.low)?;
            let fourth = a.high.checked_mul(b.high)?;
            Some(Interval {
                low: first.min(second).min(third).min(fourth),
                high: first.max(second).max(third).max(fourth),
            })
        }
        Operator::Divide | Operator::Remainder => None,
    }
}

/// The range of a negated value.
pub(crate) fn negate_interval(range: Interval) -> Option<Interval> {
    if range.is_empty() {
        return None;
    }
    Some(Interval {
        low: range.high.checked_neg()?,
        high: range.low.checked_neg()?,
    })
}

/// The value of a constant word in a type.
pub(crate) fn interpret(number: NumberType, raw: u64) -> Option<i128> {
    let shape = whole(number)?;
    if shape.signed {
        let value = raw.cast_signed();
        if shape.bits == 64 {
            return Some(i128::from(value));
        }
        let shift = 64 - shape.bits;
        let extended = (value << shift) >> shift;
        Some(i128::from(extended))
    } else {
        let masked = if shape.bits == 64 {
            raw
        } else {
            raw & ((1_u64 << shape.bits) - 1)
        };
        Some(i128::from(masked))
    }
}

/// The word of a constant value in a type.
pub(crate) fn canonical(number: NumberType, value: i128) -> Option<u64> {
    let full = range_of(number)?;
    if !full.contains(value) {
        return None;
    }
    match number {
        NumberType::I8 | NumberType::I16 | NumberType::I32 | NumberType::I64 => {
            i64::try_from(value).ok().map(i64::cast_unsigned)
        }
        NumberType::U8
        | NumberType::U16
        | NumberType::U32
        | NumberType::U64
        | NumberType::Usize => u64::try_from(value).ok(),
        NumberType::F32 | NumberType::F64 => None,
    }
}

/// A single point.
pub(crate) fn exact(value: i128) -> Interval {
    Interval {
        low: value,
        high: value,
    }
}

/// The truth of a comparison from the intervals of its two sides.
pub(crate) fn comparison_truth(
    operator: Comparison,
    a: Interval,
    b: Interval,
) -> Option<super::key::Truth> {
    use super::key::Truth;
    if a.is_empty() || b.is_empty() {
        return None;
    }
    match operator {
        Comparison::Equal => {
            if a.high < b.low || b.high < a.low {
                Some(Truth::Fails)
            } else if a.low == a.high && b.low == b.high && a.low == b.low {
                Some(Truth::Holds)
            } else {
                None
            }
        }
        Comparison::NotEqual => comparison_truth(Comparison::Equal, a, b).map(Truth::flip),
        Comparison::Less => {
            if a.high < b.low {
                Some(Truth::Holds)
            } else if a.low >= b.high {
                Some(Truth::Fails)
            } else {
                None
            }
        }
        Comparison::LessOrEqual => {
            if a.high <= b.low {
                Some(Truth::Holds)
            } else if a.low > b.high {
                Some(Truth::Fails)
            } else {
                None
            }
        }
        Comparison::Greater => comparison_truth(Comparison::Less, b, a),
        Comparison::GreaterOrEqual => comparison_truth(Comparison::LessOrEqual, b, a),
    }
}

#[cfg(test)]
mod tests {
    use asterion_mir::Operator;

    use super::{Interval, result_interval};

    // [TYP-43]
    #[test]
    fn an_operation_with_an_empty_input_interval_has_no_result_interval() {
        let empty = Interval { low: 10, high: 5 };
        let ordinary = Interval { low: 0, high: 10 };
        assert_eq!(result_interval(Operator::Subtract, empty, ordinary), None);
        assert_eq!(result_interval(Operator::Subtract, ordinary, empty), None);
        assert_eq!(result_interval(Operator::Multiply, empty, ordinary), None);
        assert_eq!(result_interval(Operator::Multiply, ordinary, empty), None);
    }
}
