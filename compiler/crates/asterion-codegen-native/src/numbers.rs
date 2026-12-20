//! Arithmetic and comparisons of numbers, with the checks of overflow and division by zero
//! (TYP-43, TYP-44), and the order of floating-point numbers with `NaN` (TYP-47).

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_mir::{Comparison, LocalId, Operator, StaticId};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F32, F64, I8, I32, I64};
use cranelift_codegen::ir::{InstBuilder, MemFlags, Value};

use crate::function::Translator;
use crate::problem::{Made, Problem};
use crate::symbols::Symbol;

/// The two operands of a calculation.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Operands<T> {
    /// The left one.
    pub(crate) left: T,
    /// The right one.
    pub(crate) right: T,
}

impl<T> Operands<T> {
    /// The operands `left` and `right`.
    pub(crate) fn of(left: T, right: T) -> Self {
        Operands { left, right }
    }
}

/// How a type of numbers is kept in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    /// Whole numbers with a sign, sign-extended to 64 bits, from `min` to `max`.
    Signed(i64, i64),
    /// Whole numbers without a sign, from 0 to `max`.
    Unsigned(u64),
    /// `f32`, by its bits in the lower half.
    F32,
    /// `f64`, by its bits.
    F64,
}

fn family(number: NumberType) -> Family {
    match number {
        NumberType::I8 => Family::Signed(i8::MIN.into(), i8::MAX.into()),
        NumberType::I16 => Family::Signed(i16::MIN.into(), i16::MAX.into()),
        NumberType::I32 => Family::Signed(i32::MIN.into(), i32::MAX.into()),
        NumberType::I64 => Family::Signed(i64::MIN, i64::MAX),
        NumberType::U8 => Family::Unsigned(u8::MAX.into()),
        NumberType::U16 => Family::Unsigned(u16::MAX.into()),
        NumberType::U32 => Family::Unsigned(u32::MAX.into()),
        NumberType::U64 => Family::Unsigned(u64::MAX),
        NumberType::Usize => Family::Unsigned((1 << 53) - 1),
        NumberType::F32 => Family::F32,
        NumberType::F64 => Family::F64,
    }
}

/// Whether the numbers of the type use all 64 bits, so that only the flag of overflow tells that a
/// result does not fit.
fn fills_word(family: Family) -> bool {
    matches!(
        family,
        Family::Signed(i64::MIN, i64::MAX) | Family::Unsigned(u64::MAX)
    )
}

impl Translator<'_, '_> {
    /// `left operator right`.
    pub(crate) fn arithmetic(
        &mut self,
        operator: Operator,
        number: NumberType,
        operands: Operands<LocalId>,
        place: Option<StaticId>,
    ) -> Made<Value> {
        let (left, right) = (self.get(operands.left)?, self.get(operands.right)?);
        match family(number) {
            Family::F32 | Family::F64 => self.float_arithmetic(operator, number, left, right),
            Family::Signed(..) | Family::Unsigned(_) => {
                self.integer_arithmetic(operator, number, Operands { left, right }, place)
            }
        }
    }

    fn integer_arithmetic(
        &mut self,
        operator: Operator,
        number: NumberType,
        Operands { left, right }: Operands<Value>,
        place: Option<StaticId>,
    ) -> Made<Value> {
        let family = family(number);
        let signed = matches!(family, Family::Signed(..));
        let (result, overflow) = match operator {
            Operator::Add if signed => self.builder.ins().sadd_overflow(left, right),
            Operator::Add => self.builder.ins().uadd_overflow(left, right),
            Operator::Subtract if signed => self.builder.ins().ssub_overflow(left, right),
            Operator::Subtract => self.builder.ins().usub_overflow(left, right),
            Operator::Multiply if signed => self.builder.ins().smul_overflow(left, right),
            Operator::Multiply => self.builder.ins().umul_overflow(left, right),
            Operator::Divide | Operator::Remainder => {
                return self.division(operator, number, Operands { left, right }, place);
            }
        };
        // A type that fills the word cannot have a result outside of it, and the flag alone is
        // what the branch tests, so that the processor does one jump on it.
        let failed = if fills_word(family) {
            overflow
        } else {
            let outside = self.outside(family, result);
            let overflow = self.builder.ins().uextend(I64, overflow);
            self.builder.ins().bor(overflow, outside)
        };
        self.fail_if(failed, number, place)?;
        Ok(result)
    }

    /// 1 if a number in 64 bits does not fit the type, otherwise 0.
    fn outside(&mut self, family: Family, value: Value) -> Value {
        let (below, above) = match family {
            Family::Signed(i64::MIN, i64::MAX)
            | Family::Unsigned(u64::MAX)
            | Family::F32
            | Family::F64 => {
                return self.builder.ins().iconst(I64, 0);
            }
            Family::Signed(min, max) => (
                self.builder
                    .ins()
                    .icmp_imm(IntCC::SignedLessThan, value, min),
                self.builder
                    .ins()
                    .icmp_imm(IntCC::SignedGreaterThan, value, max),
            ),
            Family::Unsigned(max) => {
                let above = self.builder.ins().icmp_imm(
                    IntCC::UnsignedGreaterThan,
                    value,
                    max.cast_signed(),
                );
                (self.builder.ins().iconst(I8, 0), above)
            }
        };
        let either = self.builder.ins().bor(below, above);
        self.builder.ins().uextend(I64, either)
    }

    /// Panics because the result does not fit, if `failed` is not zero.
    fn fail_if(&mut self, failed: Value, number: NumberType, place: Option<StaticId>) -> Made<()> {
        let (bad, good) = (self.builder.create_block(), self.builder.create_block());
        self.builder.ins().brif(failed, bad, &[], good, &[]);
        self.builder.set_cold_block(bad);
        self.builder.switch_to_block(bad);
        let code = self.builder.ins().iconst(I64, number.code().cast_signed());
        let place = self.place(place);
        let message = self.runtime(RuntimeFunction::Overflow, &[code, place])?;
        self.panicked(message);
        self.builder.switch_to_block(good);
        Ok(())
    }

    /// The text of a place in the code, or zero.
    fn place(&mut self, place: Option<StaticId>) -> Value {
        match place {
            Some(place) => self.address(Symbol::Static(place)),
            None => self.builder.ins().iconst(I64, 0),
        }
    }

    fn division(
        &mut self,
        operator: Operator,
        number: NumberType,
        Operands { left, right }: Operands<Value>,
        place: Option<StaticId>,
    ) -> Made<Value> {
        let (bad, good) = (self.builder.create_block(), self.builder.create_block());
        self.builder.ins().brif(right, good, &[], bad, &[]);
        self.builder.set_cold_block(bad);
        self.builder.switch_to_block(bad);
        let at = self.place(place);
        let message = self.runtime(RuntimeFunction::DivisionByZero, &[at])?;
        self.panicked(message);
        self.builder.switch_to_block(good);
        let family = family(number);
        if !matches!(family, Family::Signed(..)) {
            return Ok(match operator {
                Operator::Remainder => self.builder.ins().urem(left, right),
                Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide => {
                    self.builder.ins().udiv(left, right)
                }
            });
        }
        // The smallest number divided by -1 does not fit, and the machine fails on it: the
        // remainder is zero then, and the quotient is checked against the range.
        let minus_one = self.builder.ins().icmp_imm(IntCC::Equal, right, -1);
        let (special, normal, after) = (
            self.builder.create_block(),
            self.builder.create_block(),
            self.builder.create_block(),
        );
        self.builder.append_block_param(after, I64);
        self.builder
            .ins()
            .brif(minus_one, special, &[], normal, &[]);
        self.builder.switch_to_block(special);
        let negated = match operator {
            Operator::Remainder => self.builder.ins().iconst(I64, 0),
            Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide => {
                let zero = self.builder.ins().iconst(I64, 0);
                let (negated, overflow) = self.builder.ins().ssub_overflow(zero, left);
                let outside = self.outside(family, negated);
                let overflow = self.builder.ins().uextend(I64, overflow);
                let failed = self.builder.ins().bor(overflow, outside);
                self.fail_if(failed, number, place)?;
                negated
            }
        };
        self.builder.ins().jump(after, &[negated.into()]);
        self.builder.switch_to_block(normal);
        let result = match operator {
            Operator::Remainder => self.builder.ins().srem(left, right),
            Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide => {
                self.builder.ins().sdiv(left, right)
            }
        };
        self.builder.ins().jump(after, &[result.into()]);
        self.builder.switch_to_block(after);
        let params = self.builder.block_params(after);
        params
            .first()
            .copied()
            .ok_or(Problem::Broken("no block parameter"))
    }

    fn float_arithmetic(
        &mut self,
        operator: Operator,
        number: NumberType,
        left: Value,
        right: Value,
    ) -> Made<Value> {
        if operator == Operator::Remainder {
            let code = self.builder.ins().iconst(I64, number.code().cast_signed());
            return self.runtime(RuntimeFunction::FloatRemainder, &[left, right, code]);
        }
        let (left, right) = (self.as_float(number, left), self.as_float(number, right));
        let result = match operator {
            Operator::Add => self.builder.ins().fadd(left, right),
            Operator::Subtract => self.builder.ins().fsub(left, right),
            Operator::Multiply => self.builder.ins().fmul(left, right),
            Operator::Divide | Operator::Remainder => self.builder.ins().fdiv(left, right),
        };
        Ok(self.as_word(number, result))
    }

    pub(crate) fn as_float(&mut self, number: NumberType, word: Value) -> Value {
        let flags = MemFlags::new();
        if number == NumberType::F32 {
            let low = self.builder.ins().ireduce(I32, word);
            return self.builder.ins().bitcast(F32, flags, low);
        }
        self.builder.ins().bitcast(F64, flags, word)
    }

    pub(crate) fn as_word(&mut self, number: NumberType, value: Value) -> Value {
        let flags = MemFlags::new();
        if number == NumberType::F32 {
            let bits = self.builder.ins().bitcast(I32, flags, value);
            return self.builder.ins().uextend(I64, bits);
        }
        self.builder.ins().bitcast(I64, flags, value)
    }

    /// `-operand`.
    pub(crate) fn negate(
        &mut self,
        number: NumberType,
        operand: LocalId,
        place: Option<StaticId>,
    ) -> Made<Value> {
        let operand = self.get(operand)?;
        match family(number) {
            Family::F32 | Family::F64 => {
                let value = self.as_float(number, operand);
                let negated = self.builder.ins().fneg(value);
                Ok(self.as_word(number, negated))
            }
            Family::Signed(..) | Family::Unsigned(_) => {
                let zero = self.builder.ins().iconst(I64, 0);
                let operands = Operands {
                    left: zero,
                    right: operand,
                };
                self.integer_arithmetic(Operator::Subtract, number, operands, place)
            }
        }
    }

    /// Compares two numbers: 1 if the comparison holds, otherwise 0.
    pub(crate) fn compare_numbers(
        &mut self,
        operator: Comparison,
        number: NumberType,
        left: Value,
        right: Value,
    ) -> Value {
        let condition = match family(number) {
            Family::F32 | Family::F64 => return self.compare_floats(operator, number, left, right),
            Family::Signed(..) => signed(operator),
            Family::Unsigned(_) => unsigned(operator),
        };
        let result = self.builder.ins().icmp(condition, left, right);
        self.builder.ins().uextend(I64, result)
    }

    /// Compares two words that are `Bool`, `Char`, or `()`.
    pub(crate) fn compare_words(
        &mut self,
        operator: Comparison,
        left: Value,
        right: Value,
    ) -> Value {
        let result = self.builder.ins().icmp(unsigned(operator), left, right);
        self.builder.ins().uextend(I64, result)
    }

    /// Compares two texts (TYP-49).
    pub(crate) fn compare_text(
        &mut self,
        operator: Comparison,
        left: Value,
        right: Value,
    ) -> Made<Value> {
        match operator {
            Comparison::Equal => self.runtime(RuntimeFunction::TextEqual, &[left, right]),
            Comparison::NotEqual => {
                let equal = self.runtime(RuntimeFunction::TextEqual, &[left, right])?;
                Ok(self.builder.ins().bxor_imm(equal, 1))
            }
            Comparison::Less
            | Comparison::LessOrEqual
            | Comparison::Greater
            | Comparison::GreaterOrEqual => {
                let order = self.runtime(RuntimeFunction::TextCompare, &[left, right])?;
                let result = self.builder.ins().icmp_imm(signed(operator), order, 0);
                Ok(self.builder.ins().uextend(I64, result))
            }
        }
    }

    /// `NaN` equals itself and is greater than every other number (TYP-47).
    fn compare_floats(
        &mut self,
        operator: Comparison,
        number: NumberType,
        left: Value,
        right: Value,
    ) -> Value {
        let (left, right) = (self.as_float(number, left), self.as_float(number, right));
        let left_nan = self.builder.ins().fcmp(FloatCC::Unordered, left, left);
        let right_nan = self.builder.ins().fcmp(FloatCC::Unordered, right, right);
        let ordered = |this: &mut Self, condition| this.builder.ins().fcmp(condition, left, right);
        let equal = ordered(self, FloatCC::Equal);
        let both = self.builder.ins().band(left_nan, right_nan);
        let equal = self.builder.ins().bor(equal, both);
        let less = ordered(self, FloatCC::LessThan);
        let only_right = self.builder.ins().band_not(right_nan, left_nan);
        let less = self.builder.ins().bor(less, only_right);
        let result = match operator {
            Comparison::Equal => equal,
            Comparison::NotEqual => self.builder.ins().bxor_imm(equal, 1),
            Comparison::Less => less,
            Comparison::LessOrEqual => self.builder.ins().bor(less, equal),
            Comparison::Greater => {
                let either = self.builder.ins().bor(less, equal);
                self.builder.ins().bxor_imm(either, 1)
            }
            Comparison::GreaterOrEqual => self.builder.ins().bxor_imm(less, 1),
        };
        self.builder.ins().uextend(I64, result)
    }
}

fn signed(operator: Comparison) -> IntCC {
    match operator {
        Comparison::Equal => IntCC::Equal,
        Comparison::NotEqual => IntCC::NotEqual,
        Comparison::Less => IntCC::SignedLessThan,
        Comparison::LessOrEqual => IntCC::SignedLessThanOrEqual,
        Comparison::Greater => IntCC::SignedGreaterThan,
        Comparison::GreaterOrEqual => IntCC::SignedGreaterThanOrEqual,
    }
}

fn unsigned(operator: Comparison) -> IntCC {
    match operator {
        Comparison::Equal => IntCC::Equal,
        Comparison::NotEqual => IntCC::NotEqual,
        Comparison::Less => IntCC::UnsignedLessThan,
        Comparison::LessOrEqual => IntCC::UnsignedLessThanOrEqual,
        Comparison::Greater => IntCC::UnsignedGreaterThan,
        Comparison::GreaterOrEqual => IntCC::UnsignedGreaterThanOrEqual,
    }
}
