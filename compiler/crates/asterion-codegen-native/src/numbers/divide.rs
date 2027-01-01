//! Division and remainder by a divisor that the facts know, which is not a constant in the code.

use asterion_abi::NumberType;
use asterion_mir::{Operator, Unfit};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{InstBuilder, InstructionData, Opcode, Value};

use crate::facts::{self, Family};
use crate::function::Translator;
use crate::numbers::Operands;
use crate::problem::{Made, Problem};

/// The multiply and shift of an unsigned division by a constant.
struct Magic {
    factor: u64,
    shift: u32,
    add: bool,
}

/// A division by a number that the facts know.
#[derive(Debug, Clone, Copy)]
pub(super) struct Division {
    /// What is calculated.
    pub(super) operator: Operator,
    /// The type of the number.
    pub(super) number: NumberType,
    /// The left number.
    pub(super) left: Value,
    /// The divisor, which is not zero.
    pub(super) divisor: i128,
    /// What happens if negating the smallest number overflows.
    pub(super) unfit: Unfit,
}

impl Translator<'_, '_> {
    /// Whether a value is a machine constant.
    pub(super) fn is_constant_word(&self, value: Value) -> bool {
        let data = &self.builder.func.dfg;
        let Some(inst) = data.value_def(value).inst() else {
            return false;
        };
        matches!(
            data.insts[inst],
            InstructionData::UnaryImm {
                opcode: Opcode::Iconst,
                ..
            }
        )
    }

    /// `left / divisor` or `left % divisor`, where the facts know the divisor.
    pub(super) fn constant_division(&mut self, division: Division) -> Made<Value> {
        match (division.operator, facts::family(division.number)) {
            (Operator::Divide | Operator::Remainder, Family::Signed(..)) => {
                let divisor = i64::try_from(division.divisor)
                    .map_err(|_| Problem::Broken("a signed divisor"))?;
                if divisor == 1 || divisor == -1 {
                    return self.unit_signed_division(division, divisor);
                }
                self.signed_constant_division(division, divisor)
            }
            (Operator::Divide | Operator::Remainder, Family::Unsigned(_)) => {
                self.unsigned_constant_division(division)
            }
            (Operator::Divide | Operator::Remainder, Family::F32 | Family::F64) => Err(
                Problem::Broken("a whole-number division of a number with a point"),
            ),
            (Operator::Add | Operator::Subtract | Operator::Multiply, _) => {
                Err(Problem::Broken("a division that is not one"))
            }
        }
    }

    /// Division or remainder by 1 or -1.
    fn unit_signed_division(&mut self, division: Division, divisor: i64) -> Made<Value> {
        let Division {
            operator,
            number,
            left,
            unfit,
            ..
        } = division;
        if operator == Operator::Remainder || divisor == 1 {
            return Ok(match operator {
                Operator::Divide => left,
                Operator::Remainder => self.builder.ins().iconst(I64, 0),
                Operator::Add | Operator::Subtract | Operator::Multiply => {
                    return Err(Problem::Broken("a division that is not one"));
                }
            });
        }
        let zero = self.builder.ins().iconst(I64, 0);
        self.integer_arithmetic(Operator::Subtract, number, Operands::of(zero, left), unfit)
    }

    /// Signed division or remainder by a known divider other than 1 and -1.
    fn signed_constant_division(&mut self, division: Division, divisor: i64) -> Made<Value> {
        let Division { operator, left, .. } = division;
        let magnitude = divisor.unsigned_abs();
        let quotient = if divisor > 0 && magnitude.is_power_of_two() {
            self.signed_power_quotient(left, magnitude)?
        } else {
            let sign = self.builder.ins().sshr_imm(left, 63);
            let flipped = self.builder.ins().bxor(left, sign);
            let magnitude_of_left = self.builder.ins().isub(flipped, sign);
            let quotient = self.unsigned_quotient(magnitude_of_left, magnitude)?;
            let mask = if divisor < 0 {
                self.builder.ins().bxor_imm(sign, -1)
            } else {
                sign
            };
            let flipped = self.builder.ins().bxor(quotient, mask);
            self.builder.ins().isub(flipped, mask)
        };
        match operator {
            Operator::Divide => Ok(quotient),
            Operator::Remainder => Ok(self.remainder_from_quotient(left, quotient, divisor)),
            Operator::Add | Operator::Subtract | Operator::Multiply => {
                Err(Problem::Broken("a division that is not one"))
            }
        }
    }

    /// `left / 2^k` for signed `left` and positive `2^k`.
    fn signed_power_quotient(&mut self, left: Value, magnitude: u64) -> Made<Value> {
        let shift = magnitude.trailing_zeros();
        let mask = i64::try_from(magnitude - 1)
            .map_err(|_| Problem::Broken("a signed power of two that is too large"))?;
        let sign = self.builder.ins().sshr_imm(left, 63);
        let bias = self.builder.ins().band_imm(sign, mask);
        let adjusted = self.builder.ins().iadd(left, bias);
        Ok(self.builder.ins().sshr_imm(adjusted, i64::from(shift)))
    }

    /// Unsigned division or remainder by a known positive divider.
    fn unsigned_constant_division(&mut self, division: Division) -> Made<Value> {
        let Division {
            operator,
            left,
            divisor,
            ..
        } = division;
        let divisor = u64::try_from(divisor).map_err(|_| Problem::Broken("an unsigned divisor"))?;
        if divisor == 1 {
            return Ok(match operator {
                Operator::Divide => left,
                Operator::Remainder => self.builder.ins().iconst(I64, 0),
                Operator::Add | Operator::Subtract | Operator::Multiply => {
                    return Err(Problem::Broken("a division that is not one"));
                }
            });
        }
        if divisor.is_power_of_two() {
            let shift = divisor.trailing_zeros();
            return Ok(match operator {
                Operator::Divide => self.builder.ins().ushr_imm(left, i64::from(shift)),
                Operator::Remainder => {
                    let mask = (divisor - 1).cast_signed();
                    self.builder.ins().band_imm(left, mask)
                }
                Operator::Add | Operator::Subtract | Operator::Multiply => {
                    return Err(Problem::Broken("a division that is not one"));
                }
            });
        }
        let quotient = self.unsigned_quotient(left, divisor)?;
        match operator {
            Operator::Divide => Ok(quotient),
            Operator::Remainder => {
                Ok(self.remainder_from_quotient(left, quotient, divisor.cast_signed()))
            }
            Operator::Add | Operator::Subtract | Operator::Multiply => {
                Err(Problem::Broken("a division that is not one"))
            }
        }
    }

    /// `left / divisor` for unsigned `left` and a non-power-of-two `divisor` of at least 3.
    fn unsigned_quotient(&mut self, left: Value, divisor: u64) -> Made<Value> {
        if divisor.is_power_of_two() {
            let shift = divisor.trailing_zeros();
            return Ok(self.builder.ins().ushr_imm(left, i64::from(shift)));
        }
        let Magic { factor, shift, add } = magic_u64(divisor)?;
        let factor = self.builder.ins().iconst(I64, factor.cast_signed());
        let high = self.builder.ins().umulhi(left, factor);
        if !add {
            if shift == 0 {
                return Ok(high);
            }
            return Ok(self.builder.ins().ushr_imm(high, i64::from(shift)));
        }
        let difference = self.builder.ins().isub(left, high);
        let half = self.builder.ins().ushr_imm(difference, 1);
        let sum = self.builder.ins().iadd(half, high);
        let rest = shift.saturating_sub(1);
        if rest == 0 {
            return Ok(sum);
        }
        Ok(self.builder.ins().ushr_imm(sum, i64::from(rest)))
    }

    /// `left - quotient * divisor`, which cannot overflow.
    fn remainder_from_quotient(&mut self, left: Value, quotient: Value, divisor: i64) -> Value {
        let product = self.builder.ins().imul_imm(quotient, divisor);
        self.builder.ins().isub(left, product)
    }
}

/// Computes the unsigned magic number, shift, and whether the add form is needed.
fn magic_u64(divisor: u64) -> Made<Magic> {
    if divisor < 2 || divisor.is_power_of_two() {
        return Err(Problem::Broken("a divisor that is not a constant magic"));
    }
    let width = 64u32 - (divisor - 1).leading_zeros();
    let numerator = if width == 64 {
        let divisor = u128::from(divisor);
        let all = u128::MAX;
        let rounds = u128::from(all % divisor == divisor - 1);
        all / divisor + rounds + 1
    } else {
        (1u128 << (64 + width)) / u128::from(divisor) + 1
    };
    let limit = 1u128 << 64;
    if numerator < limit {
        let factor = u64::try_from(numerator)
            .map_err(|_| Problem::Broken("a magic number that is too large"))?;
        Ok(Magic {
            factor,
            shift: width,
            add: false,
        })
    } else {
        let factor = u64::try_from(numerator - limit)
            .map_err(|_| Problem::Broken("a magic number that is too large"))?;
        Ok(Magic {
            factor,
            shift: width,
            add: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::magic_u64;

    // [TYP-44]
    #[test]
    fn a_magic_number_divides_every_unsigned_number() {
        let mut divisors = vec![3, 5, 7, 10, 100, 1000, 1_000_003, u32::MAX.into()];
        divisors.extend([
            (1u64 << 63) - 1,
            1u64 << 63,
            (1u64 << 63) + 1,
            u64::MAX - 1,
            u64::MAX,
        ]);
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..300 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            divisors.push(state);
        }
        for divisor in divisors {
            if divisor < 2 || divisor.is_power_of_two() {
                continue;
            }
            let magic = magic_u64(divisor).unwrap();
            let mut values = vec![
                0,
                1,
                divisor - 1,
                divisor,
                divisor.wrapping_add(1),
                1 << 63,
                u64::MAX,
            ];
            let mut next = divisor.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            for _ in 0..8 {
                next = next.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                values.push(next);
            }
            for value in values {
                let high =
                    u64::try_from((u128::from(value) * u128::from(magic.factor)) >> 64).unwrap();
                let quotient = if magic.add {
                    let difference = value - high;
                    let sum = (difference >> 1) + high;
                    sum >> (magic.shift - 1)
                } else {
                    high >> magic.shift
                };
                assert_eq!(quotient, value / divisor, "{value} / {divisor}");
            }
        }
    }
}
