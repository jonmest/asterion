//! Conversions, wrapping arithmetic, bit operations, and the floating-point operations with a
//! machine instruction (TYP-46, TYP-43, TYP-48, TYP-47).

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_mir::{BitOperator, FloatOperator, LocalId, Operator, Value as MirValue};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F32, F64, I64};
use cranelift_codegen::ir::{InstBuilder, MemFlags, Type, Value};

use crate::facts;
use crate::function::Translator;
use crate::numbers::Operands;
use crate::problem::{Made, Problem};

/// Whether an integer type has a sign, and how many bits it has.
#[derive(Debug, Clone, Copy)]
struct IntegerShape {
    /// Whether it is signed.
    signed: bool,
    /// Its width in bits.
    bits: u32,
}

/// The sign and width of a type of whole numbers, or `None` for a floating-point type.
fn integer_shape(number: NumberType) -> Option<IntegerShape> {
    match number {
        NumberType::I8 => Some(IntegerShape {
            signed: true,
            bits: 8,
        }),
        NumberType::I16 => Some(IntegerShape {
            signed: true,
            bits: 16,
        }),
        NumberType::I32 => Some(IntegerShape {
            signed: true,
            bits: 32,
        }),
        NumberType::I64 => Some(IntegerShape {
            signed: true,
            bits: 64,
        }),
        NumberType::U8 => Some(IntegerShape {
            signed: false,
            bits: 8,
        }),
        NumberType::U16 => Some(IntegerShape {
            signed: false,
            bits: 16,
        }),
        NumberType::U32 => Some(IntegerShape {
            signed: false,
            bits: 32,
        }),
        NumberType::U64 => Some(IntegerShape {
            signed: false,
            bits: 64,
        }),
        NumberType::Usize => Some(IntegerShape {
            signed: false,
            bits: 53,
        }),
        NumberType::F32 | NumberType::F64 => None,
    }
}

/// The Cranelift type of a floating-point number.
fn float_type(number: NumberType) -> Made<Type> {
    if number == NumberType::F32 {
        Ok(F32)
    } else if number == NumberType::F64 {
        Ok(F64)
    } else {
        Err(Problem::Broken("a float type that is not one"))
    }
}

impl Translator<'_, '_> {
    /// Converts a number to another type (TYP-46).
    pub(crate) fn convert(
        &mut self,
        from: NumberType,
        to: NumberType,
        operand: LocalId,
    ) -> Made<Value> {
        let value = self.get(operand)?;
        if from == NumberType::F32 || from == NumberType::F64 {
            return self.convert_float(from, to, value);
        }
        if to == NumberType::F32 || to == NumberType::F64 {
            let shape =
                integer_shape(from).ok_or(Problem::Broken("a conversion without a type"))?;
            let ty = float_type(to)?;
            let result = if shape.signed {
                self.builder.ins().fcvt_from_sint(ty, value)
            } else {
                self.builder.ins().fcvt_from_uint(ty, value)
            };
            return Ok(self.as_word(to, result));
        }
        if integer_shape(to).is_none() {
            return Err(Problem::Broken(
                "a conversion to a type that is not a number",
            ));
        }
        if !facts::always_fits(from, to) {
            return Err(Problem::Broken("a conversion that can lose a value"));
        }
        // A conversion that every value of the source fits keeps the value, which is already
        // sign-extended or zero-extended in its 64-bit word.
        Ok(value)
    }

    /// Converts a floating-point number.
    fn convert_float(&mut self, from: NumberType, to: NumberType, value: Value) -> Made<Value> {
        if from == NumberType::F32 && to == NumberType::F64 {
            let value = self.as_float(from, value);
            let promoted = self.builder.ins().fpromote(F64, value);
            return Ok(self.as_word(to, promoted));
        }
        if from == NumberType::F64 && to == NumberType::F32 {
            let value = self.as_float(from, value);
            let demoted = self.builder.ins().fdemote(F32, value);
            return Ok(self.as_word(to, demoted));
        }
        if from == to {
            return Ok(value);
        }
        // The code before found out that the number fits, so nothing is cut off but its fraction.
        let shape = integer_shape(to).ok_or(Problem::Broken("a conversion without a type"))?;
        let value = self.as_float(from, value);
        Ok(if shape.signed {
            self.builder.ins().fcvt_to_sint_sat(I64, value)
        } else {
            self.builder.ins().fcvt_to_uint_sat(I64, value)
        })
    }

    /// Brings the bits of a whole number to the shape of its type.
    fn normalize(&mut self, number: NumberType, value: Value) -> Value {
        let Some(shape) = integer_shape(number) else {
            return value;
        };
        if shape.bits == 64 {
            return value;
        }
        if shape.signed {
            let shift = i64::from(64 - shape.bits);
            let shifted = self.builder.ins().ishl_imm(value, shift);
            self.builder.ins().sshr_imm(shifted, shift)
        } else {
            let mask = ((1u64 << shape.bits) - 1).cast_signed();
            self.builder.ins().band_imm(value, mask)
        }
    }

    /// Arithmetic on a whole number that goes around at the ends of its type (TYP-43).
    pub(crate) fn wrapping(
        &mut self,
        operator: Operator,
        number: NumberType,
        operands: Operands<LocalId>,
    ) -> Made<Value> {
        let (left, right) = (self.get(operands.left)?, self.get(operands.right)?);
        let result = match operator {
            Operator::Add => self.builder.ins().iadd(left, right),
            Operator::Subtract => self.builder.ins().isub(left, right),
            Operator::Multiply => self.builder.ins().imul(left, right),
            Operator::Divide | Operator::Remainder => {
                return Err(Problem::Broken("wrapping division"));
            }
        };
        Ok(self.normalize(number, result))
    }

    /// An operation on the bits of a whole number (TYP-48).
    pub(crate) fn bits(
        &mut self,
        operator: BitOperator,
        number: NumberType,
        operands: Operands<LocalId>,
    ) -> Made<Value> {
        let (left, right) = (self.get(operands.left)?, self.get(operands.right)?);
        let shape = integer_shape(number).ok_or(Problem::Broken("bits of a float"))?;
        let result = match operator {
            BitOperator::And => self.builder.ins().band(left, right),
            BitOperator::Or => self.builder.ins().bor(left, right),
            BitOperator::Xor => self.builder.ins().bxor(left, right),
            BitOperator::ShiftLeft => {
                if !self.current_safety().shift_safe() {
                    self.check_shift(number, shape.bits, right)?;
                }
                self.builder.ins().ishl(left, right)
            }
            BitOperator::ShiftRight => {
                if !self.current_safety().shift_safe() {
                    self.check_shift(number, shape.bits, right)?;
                }
                if shape.signed {
                    self.builder.ins().sshr(left, right)
                } else {
                    self.builder.ins().ushr(left, right)
                }
            }
        };
        Ok(self.normalize(number, result))
    }

    /// Panics if a shift is by the width of the type or more (TYP-48).
    fn check_shift(&mut self, number: NumberType, bits: u32, count: Value) -> Made<()> {
        let too_wide =
            self.builder
                .ins()
                .icmp_imm(IntCC::UnsignedGreaterThanOrEqual, count, i64::from(bits));
        let (bad, good) = (self.builder.create_block(), self.builder.create_block());
        self.builder.ins().brif(too_wide, bad, &[], good, &[]);
        self.builder.set_cold_block(bad);
        self.enter(bad);
        let code = self.builder.ins().iconst(I64, number.code().cast_signed());
        let message = self.runtime(RuntimeFunction::ShiftTooWide, &[count, code])?;
        self.panicked(message);
        self.enter(good);
        Ok(())
    }

    /// A floating-point operation that a machine instruction does (TYP-47).
    pub(crate) fn float(
        &mut self,
        operator: FloatOperator,
        number: NumberType,
        operand: LocalId,
    ) -> Made<Value> {
        let word = self.get(operand)?;
        match operator {
            FloatOperator::IsNan => {
                let value = self.as_float(number, word);
                let nan = self.builder.ins().fcmp(FloatCC::Unordered, value, value);
                Ok(self.builder.ins().uextend(I64, nan))
            }
            FloatOperator::IsFinite => {
                let exponent = if number == NumberType::F32 {
                    0x7f80_0000_i64
                } else if number == NumberType::F64 {
                    0x7ff0_0000_0000_0000_i64
                } else {
                    return Err(Problem::Broken("a float that is not one"));
                };
                let masked = self.builder.ins().band_imm(word, exponent);
                let finite = self
                    .builder
                    .ins()
                    .icmp_imm(IntCC::NotEqual, masked, exponent);
                Ok(self.builder.ins().uextend(I64, finite))
            }
            FloatOperator::Sqrt => {
                let value = self.as_float(number, word);
                let result = self.builder.ins().sqrt(value);
                Ok(self.as_word(number, result))
            }
            FloatOperator::Abs => {
                let value = self.as_float(number, word);
                let result = self.builder.ins().fabs(value);
                Ok(self.as_word(number, result))
            }
            FloatOperator::Floor => self.round_float(number, word, Rounding::Floor),
            FloatOperator::Ceil => self.round_float(number, word, Rounding::Ceil),
            FloatOperator::Trunc => self.round_float(number, word, Rounding::Trunc),
        }
    }

    /// Rounds a floating-point number to a whole number, toward zero, down, or up.
    fn round_float(&mut self, number: NumberType, word: Value, rounding: Rounding) -> Made<Value> {
        let as_double = if number == NumberType::F32 {
            let value = self.as_float(number, word);
            self.builder.ins().fpromote(F64, value)
        } else if number == NumberType::F64 {
            self.as_float(number, word)
        } else {
            return Err(Problem::Broken("a float that is not one"));
        };
        let bits = self.builder.ins().bitcast(I64, MemFlags::new(), as_double);
        let rounded = self.round_bits(bits, rounding);
        let result = self.builder.ins().bitcast(F64, MemFlags::new(), rounded);
        if number == NumberType::F32 {
            let demoted = self.builder.ins().fdemote(F32, result);
            return Ok(self.as_word(number, demoted));
        }
        Ok(self.as_word(number, result))
    }

    /// Rounds the bits of a floating-point number to a whole number (TYP-47).
    fn round_bits(&mut self, bits: Value, rounding: Rounding) -> Value {
        let sign_mask = 0x8000_0000_0000_0000_u64.cast_signed();
        let sign = self.builder.ins().band_imm(bits, sign_mask);
        let abs = self.builder.ins().band_imm(bits, 0x7fff_ffff_ffff_ffff_i64);
        let exp = self.builder.ins().ushr_imm(abs, 52);
        let big = self
            .builder
            .ins()
            .icmp_imm(IntCC::UnsignedGreaterThanOrEqual, exp, 1075);
        let small = self
            .builder
            .ins()
            .icmp_imm(IntCC::UnsignedLessThan, exp, 1023);
        let normal_hi = self
            .builder
            .ins()
            .icmp_imm(IntCC::UnsignedLessThan, exp, 1075);
        let normal_lo = self
            .builder
            .ins()
            .icmp_imm(IntCC::UnsignedGreaterThanOrEqual, exp, 1023);
        let normal = self.builder.ins().band(normal_hi, normal_lo);
        let zero = self.builder.ins().iconst(I64, 0);
        let one = self.builder.ins().iconst(I64, 1);
        let limit = self.builder.ins().iconst(I64, 1075);
        let raw_shift = self.builder.ins().isub(limit, exp);
        let shift = self.builder.ins().select(normal, raw_shift, zero);
        let unit = self.builder.ins().ishl(one, shift);
        let mask = self.builder.ins().isub(unit, one);
        let lowered = self.builder.ins().band_not(bits, mask);
        let fraction = self.builder.ins().band(bits, mask);
        let has_fraction = self.builder.ins().icmp_imm(IntCC::NotEqual, fraction, 0);
        let negative = self.builder.ins().icmp_imm(IntCC::SignedLessThan, bits, 0);
        let is_zero = self.builder.ins().icmp_imm(IntCC::Equal, abs, 0);
        let normal_result = self.normal_round(
            rounding,
            NormalRound {
                lowered,
                unit,
                negative,
                has_fraction,
            },
        );
        let small_result = self.small_round(
            rounding,
            SmallRound {
                bits,
                sign,
                is_zero,
                negative,
                zero,
            },
        );
        let rounded = self
            .builder
            .ins()
            .select(small, small_result, normal_result);
        self.builder.ins().select(big, bits, rounded)
    }

    /// Rounds a floating-point number from one up to 2^52 to a whole number.
    fn normal_round(&mut self, rounding: Rounding, parts: NormalRound) -> Value {
        match rounding {
            Rounding::Trunc => parts.lowered,
            Rounding::Floor => {
                let down = self.builder.ins().band(parts.negative, parts.has_fraction);
                let up_one = self.builder.ins().iadd(parts.lowered, parts.unit);
                self.builder.ins().select(down, up_one, parts.lowered)
            }
            Rounding::Ceil => {
                let up = self.builder.ins().bxor_imm(parts.negative, 1);
                let up = self.builder.ins().band(up, parts.has_fraction);
                let up_one = self.builder.ins().iadd(parts.lowered, parts.unit);
                self.builder.ins().select(up, up_one, parts.lowered)
            }
        }
    }

    /// Rounds a floating-point number below one in magnitude to a whole number.
    fn small_round(&mut self, rounding: Rounding, parts: SmallRound) -> Value {
        match rounding {
            Rounding::Trunc => self
                .builder
                .ins()
                .select(parts.is_zero, parts.bits, parts.sign),
            Rounding::Floor => {
                let minus_one = self
                    .builder
                    .ins()
                    .iconst(I64, 0xbff0_0000_0000_0000_u64.cast_signed());
                let negative_value =
                    self.builder
                        .ins()
                        .select(parts.negative, minus_one, parts.zero);
                self.builder
                    .ins()
                    .select(parts.is_zero, parts.bits, negative_value)
            }
            Rounding::Ceil => {
                let plus_one = self.builder.ins().iconst(I64, 0x3ff0_0000_0000_0000);
                let positive_value =
                    self.builder
                        .ins()
                        .select(parts.negative, parts.sign, plus_one);
                self.builder
                    .ins()
                    .select(parts.is_zero, parts.bits, positive_value)
            }
        }
    }

    /// A value that computes with numbers: conversions, wrapping, bits, and a float operation.
    pub(crate) fn number_value(&mut self, value: &MirValue) -> Made<Value> {
        if let MirValue::Convert { from, to, operand } = value {
            return self.convert(*from, *to, *operand);
        }
        if let MirValue::Wrapping {
            operator,
            number,
            left,
            right,
        } = value
        {
            return self.wrapping(*operator, *number, Operands::of(*left, *right));
        }
        if let MirValue::Bits {
            operator,
            number,
            left,
            right,
        } = value
        {
            return self.bits(*operator, *number, Operands::of(*left, *right));
        }
        if let MirValue::Float {
            operator,
            number,
            operand,
        } = value
        {
            return self.float(*operator, *number, *operand);
        }
        Err(Problem::Broken("a value that is not about numbers"))
    }
}

/// The condition code of a signed comparison.
pub(crate) fn signed_comparison(operator: asterion_mir::Comparison) -> IntCC {
    match operator {
        asterion_mir::Comparison::Equal => IntCC::Equal,
        asterion_mir::Comparison::NotEqual => IntCC::NotEqual,
        asterion_mir::Comparison::Less => IntCC::SignedLessThan,
        asterion_mir::Comparison::LessOrEqual => IntCC::SignedLessThanOrEqual,
        asterion_mir::Comparison::Greater => IntCC::SignedGreaterThan,
        asterion_mir::Comparison::GreaterOrEqual => IntCC::SignedGreaterThanOrEqual,
    }
}

/// The condition code of an unsigned comparison.
pub(crate) fn unsigned_comparison(operator: asterion_mir::Comparison) -> IntCC {
    match operator {
        asterion_mir::Comparison::Equal => IntCC::Equal,
        asterion_mir::Comparison::NotEqual => IntCC::NotEqual,
        asterion_mir::Comparison::Less => IntCC::UnsignedLessThan,
        asterion_mir::Comparison::LessOrEqual => IntCC::UnsignedLessThanOrEqual,
        asterion_mir::Comparison::Greater => IntCC::UnsignedGreaterThan,
        asterion_mir::Comparison::GreaterOrEqual => IntCC::UnsignedGreaterThanOrEqual,
    }
}

/// Which way a floating-point number is rounded to a whole number.
#[derive(Debug, Clone, Copy)]
enum Rounding {
    /// Toward zero.
    Trunc,
    /// Down, toward negative infinity.
    Floor,
    /// Up, toward positive infinity.
    Ceil,
}

/// The parts of a floating-point number from one up to 2^52 for rounding.
#[derive(Debug, Clone, Copy)]
struct NormalRound {
    /// The bits with the fraction below the integer removed.
    lowered: Value,
    /// One unit of the whole number, in the bits.
    unit: Value,
    /// Whether the number is negative.
    negative: Value,
    /// Whether the number has a fraction.
    has_fraction: Value,
}

/// The parts of a floating-point number below one in magnitude for rounding.
#[derive(Debug, Clone, Copy)]
struct SmallRound {
    /// The bits of the number.
    bits: Value,
    /// The sign bit of the number.
    sign: Value,
    /// Whether the number is zero.
    is_zero: Value,
    /// Whether the number is negative.
    negative: Value,
    /// The number zero.
    zero: Value,
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;
    use asterion_mir::{
        Block, Class, Convention, Function, Local, LocalId, Program, Statement, Value,
    };
    use asterion_mir::{Holds, Taken};

    fn range(number: NumberType) -> (i128, i128) {
        match number {
            NumberType::I8 => (i128::from(i8::MIN), i128::from(i8::MAX)),
            NumberType::I16 => (i128::from(i16::MIN), i128::from(i16::MAX)),
            NumberType::I32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
            NumberType::I64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
            NumberType::U8 => (0, i128::from(u8::MAX)),
            NumberType::U16 => (0, i128::from(u16::MAX)),
            NumberType::U32 => (0, i128::from(u32::MAX)),
            NumberType::U64 => (0, i128::from(u64::MAX)),
            NumberType::Usize => (0, (1_i128 << 53) - 1),
            NumberType::F32 | NumberType::F64 => (0, -1),
        }
    }

    fn fits(from: NumberType, to: NumberType) -> bool {
        let (from_low, from_high) = range(from);
        let (to_low, to_high) = range(to);
        to_low <= from_low && from_high <= to_high
    }

    // [TYP-46]
    #[test]
    fn only_a_whole_number_conversion_that_always_fits_needs_no_instruction() {
        let types = [
            NumberType::I8,
            NumberType::I16,
            NumberType::I32,
            NumberType::I64,
            NumberType::U8,
            NumberType::U16,
            NumberType::U32,
            NumberType::U64,
            NumberType::Usize,
        ];
        for from in types {
            for to in types {
                let program = convert_program_of(from, to);
                let result = crate::size(&program);
                let expected = fits(from, to);
                assert_eq!(
                    result.is_ok(),
                    expected,
                    "convert from {from:?} to {to:?}: {result:?}"
                );
                assert_eq!(
                    matches!(result, Err(crate::Problem::Broken(_))),
                    !expected,
                    "convert from {from:?} to {to:?}: {result:?}"
                );
            }
        }
    }

    fn convert_program_of(from: NumberType, to: NumberType) -> Program {
        let local = |name: &str| Local {
            name: name.to_owned(),
            class: Class::Number,
            site: None,
            holds: Holds::Value,
        };
        let body = Block(vec![
            Statement::Let(LocalId(0), Value::Number(1)),
            Statement::Let(
                LocalId(1),
                Value::Convert {
                    from,
                    to,
                    operand: LocalId(0),
                },
            ),
            Statement::Return(LocalId(1)),
        ]);
        Program {
            functions: vec![Function {
                name: "convert".to_owned(),
                convention: Convention::Code,
                parameters: Vec::new(),
                taken: Taken::NOTHING,
                locals: vec![local("value"), local("result")],
                body,
            }],
            ..Program::default()
        }
    }
}
