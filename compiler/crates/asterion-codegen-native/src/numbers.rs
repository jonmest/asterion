//! Arithmetic and comparisons of numbers, with the checks of overflow and division by zero
//! (TYP-43, TYP-44), and the order of floating-point numbers with `NaN` (TYP-47).

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_mir::{Comparison, LocalId, Operator, StaticId, Unfit};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F32, F64, I32, I64};
use cranelift_codegen::ir::{InstBuilder, MemFlags, Value};

use crate::conversions;
use crate::facts::{self, Family, SafetyEntry};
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

impl Translator<'_, '_> {
    /// What checks of the value being translated cannot fail, from local facts.
    pub(crate) fn current_safety(&self) -> SafetyEntry {
        match self.current {
            Some(local) => self.safety.of(local),
            None => SafetyEntry::default(),
        }
    }

    /// `left operator right`.
    pub(crate) fn arithmetic(
        &mut self,
        operator: Operator,
        number: NumberType,
        operands: Operands<LocalId>,
        unfit: Unfit,
    ) -> Made<Value> {
        let (left, right) = (self.get(operands.left)?, self.get(operands.right)?);
        match facts::family(number) {
            Family::F32 | Family::F64 => self.float_arithmetic(operator, number, left, right),
            Family::Signed(..) | Family::Unsigned(_) => {
                self.integer_arithmetic(operator, number, Operands { left, right }, unfit)
            }
        }
    }

    fn integer_arithmetic(
        &mut self,
        operator: Operator,
        number: NumberType,
        Operands { left, right }: Operands<Value>,
        unfit: Unfit,
    ) -> Made<Value> {
        let family = facts::family(number);
        if matches!(operator, Operator::Divide | Operator::Remainder) {
            return self.division(operator, number, Operands { left, right }, unfit);
        }
        if self.current_safety().overflow_safe() {
            return self.plain_operation(operator, left, right);
        }
        if facts::fills_word(family) {
            return self.full_word_arithmetic(operator, number, Operands { left, right }, unfit);
        }
        if matches!(operator, Operator::Multiply)
            && let Some(max) = facts::wide_unsigned_product(family)
        {
            return self.usize_multiply(max, number, Operands { left, right }, unfit);
        }
        let result = self.plain_operation(operator, left, right)?;
        self.check_range(family, result, number, unfit)?;
        Ok(result)
    }

    /// `+`, `-`, or `*` of 64-bit numbers, with the processor's flag of overflow.
    fn full_word_arithmetic(
        &mut self,
        operator: Operator,
        number: NumberType,
        Operands { left, right }: Operands<Value>,
        unfit: Unfit,
    ) -> Made<Value> {
        if matches!(facts::family(number), Family::Signed(..)) {
            let (result, overflow) = match operator {
                Operator::Add => self.builder.ins().sadd_overflow(left, right),
                Operator::Subtract => self.builder.ins().ssub_overflow(left, right),
                Operator::Multiply => self.builder.ins().smul_overflow(left, right),
                Operator::Divide | Operator::Remainder => {
                    return self.division(operator, number, Operands { left, right }, unfit);
                }
            };
            self.fail_if(overflow, number, unfit)?;
            return Ok(result);
        }
        match operator {
            Operator::Add => {
                let result = self.builder.ins().iadd(left, right);
                let failed = self
                    .builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThan, result, left);
                self.fail_if(failed, number, unfit)?;
                Ok(result)
            }
            Operator::Subtract => {
                let failed = self
                    .builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThan, left, right);
                self.fail_if(failed, number, unfit)?;
                Ok(self.builder.ins().isub(left, right))
            }
            Operator::Multiply => {
                let (result, overflow) = self.builder.ins().umul_overflow(left, right);
                self.fail_if(overflow, number, unfit)?;
                Ok(result)
            }
            Operator::Divide | Operator::Remainder => {
                self.division(operator, number, Operands { left, right }, unfit)
            }
        }
    }

    /// `usize * usize`: both the 64-bit product and the 53-bit range can be outside.
    fn usize_multiply(
        &mut self,
        max: u64,
        number: NumberType,
        Operands { left, right }: Operands<Value>,
        unfit: Unfit,
    ) -> Made<Value> {
        let (result, overflow) = self.builder.ins().umul_overflow(left, right);
        let outside =
            self.builder
                .ins()
                .icmp_imm(IntCC::UnsignedGreaterThan, result, max.cast_signed());
        let overflow = self.builder.ins().uextend(I64, overflow);
        let outside = self.builder.ins().uextend(I64, outside);
        let failed = self.builder.ins().bor(overflow, outside);
        self.fail_if(failed, number, unfit)?;
        Ok(result)
    }

    fn plain_operation(&mut self, operator: Operator, left: Value, right: Value) -> Made<Value> {
        let result = match operator {
            Operator::Add => self.builder.ins().iadd(left, right),
            Operator::Subtract => self.builder.ins().isub(left, right),
            Operator::Multiply => self.builder.ins().imul(left, right),
            Operator::Divide | Operator::Remainder => {
                return Err(Problem::Broken("a division as a plain operation"));
            }
        };
        Ok(result)
    }

    /// Panics if a narrow result is outside of its type. The operation was done in 64 bits, where
    /// the result of add, subtract, or multiply of narrow numbers fits, so one unsigned compare
    /// after moving the range down to zero is enough.
    fn check_range(
        &mut self,
        family: Family,
        result: Value,
        number: NumberType,
        unfit: Unfit,
    ) -> Made<()> {
        let failed = match family {
            Family::Signed(min, max) => {
                let offset = min
                    .checked_neg()
                    .ok_or(Problem::Broken("a range check of a full word"))?;
                let bound = max
                    .checked_sub(min)
                    .ok_or(Problem::Broken("a range check that is too wide"))?;
                let biased = self.builder.ins().iadd_imm(result, offset);
                self.builder
                    .ins()
                    .icmp_imm(IntCC::UnsignedGreaterThan, biased, bound)
            }
            Family::Unsigned(max) => {
                self.builder
                    .ins()
                    .icmp_imm(IntCC::UnsignedGreaterThan, result, max.cast_signed())
            }
            Family::F32 | Family::F64 => return Ok(()),
        };
        self.fail_if(failed, number, unfit)
    }

    /// Panics because the result does not fit, if `failed` is not zero, or leaves without a word if the value says so.
    fn fail_if(&mut self, failed: Value, number: NumberType, unfit: Unfit) -> Made<()> {
        let (bad, good) = (self.builder.create_block(), self.builder.create_block());
        self.builder.ins().brif(failed, bad, &[], good, &[]);
        self.builder.set_cold_block(bad);
        self.enter(bad);
        let message = match unfit {
            Unfit::Panics(place) => {
                let code = self.builder.ins().iconst(I64, number.code().cast_signed());
                let place = self.place(place);
                self.runtime(RuntimeFunction::Overflow, &[code, place])?
            }
            Unfit::Stops => self.builder.ins().iconst(I64, 0),
        };
        self.panicked(message);
        self.enter(good);
        Ok(())
    }

    /// The text of a place in the code, or zero.
    fn place(&mut self, place: Option<StaticId>) -> Value {
        match place {
            Some(place) => self.address(Symbol::Static(place)),
            None => self.builder.ins().iconst(I64, 0),
        }
    }

    /// `left / right` or `left % right` of whole numbers, with the checks that can still fail.
    fn division(
        &mut self,
        operator: Operator,
        number: NumberType,
        Operands { left, right }: Operands<Value>,
        unfit: Unfit,
    ) -> Made<Value> {
        let safety = self.current_safety();
        if !safety.divisor_nonzero() {
            let (bad, good) = (self.builder.create_block(), self.builder.create_block());
            self.builder.ins().brif(right, good, &[], bad, &[]);
            self.builder.set_cold_block(bad);
            self.enter(bad);
            let message = match unfit {
                Unfit::Panics(place) => {
                    let at = self.place(place);
                    self.runtime(RuntimeFunction::DivisionByZero, &[at])?
                }
                Unfit::Stops => self.builder.ins().iconst(I64, 0),
            };
            self.panicked(message);
            self.enter(good);
        }
        if !matches!(facts::family(number), Family::Signed(..)) || safety.overflow_safe() {
            return Ok(self.divide_plain(operator, number, left, right));
        }
        self.signed_division_special(operator, number, Operands { left, right }, unfit)
    }

    /// The machine instruction of a division whose divisor is not zero and whose result fits.
    fn divide_plain(
        &mut self,
        operator: Operator,
        number: NumberType,
        left: Value,
        right: Value,
    ) -> Value {
        let signed = matches!(facts::family(number), Family::Signed(..));
        match operator {
            Operator::Remainder => {
                if signed {
                    self.builder.ins().srem(left, right)
                } else {
                    self.builder.ins().urem(left, right)
                }
            }
            Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide => {
                if signed {
                    self.builder.ins().sdiv(left, right)
                } else {
                    self.builder.ins().udiv(left, right)
                }
            }
        }
    }

    /// Signed division where `-1` can meet the smallest number. The machine traps on that, so the
    /// case goes to a block of its own, which gives the checked negation, or zero for `%`.
    fn signed_division_special(
        &mut self,
        operator: Operator,
        number: NumberType,
        Operands { left, right }: Operands<Value>,
        unfit: Unfit,
    ) -> Made<Value> {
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
        self.builder.set_cold_block(special);
        self.enter(special);
        let negated = match operator {
            Operator::Remainder => self.builder.ins().iconst(I64, 0),
            Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide => {
                let zero = self.builder.ins().iconst(I64, 0);
                let operands = Operands {
                    left: zero,
                    right: left,
                };
                self.integer_arithmetic(Operator::Subtract, number, operands, unfit)?
            }
        };
        self.builder.ins().jump(after, &[negated.into()]);
        self.enter(normal);
        let result = self.divide_plain(operator, number, left, right);
        self.builder.ins().jump(after, &[result.into()]);
        self.enter(after);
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
        unfit: Unfit,
    ) -> Made<Value> {
        let operand = self.get(operand)?;
        match facts::family(number) {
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
                self.integer_arithmetic(Operator::Subtract, number, operands, unfit)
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
        let condition = match facts::family(number) {
            Family::F32 | Family::F64 => return self.compare_floats(operator, number, left, right),
            Family::Signed(..) => conversions::signed_comparison(operator),
            Family::Unsigned(_) => conversions::unsigned_comparison(operator),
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
        let result =
            self.builder
                .ins()
                .icmp(conversions::unsigned_comparison(operator), left, right);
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
                let result =
                    self.builder
                        .ins()
                        .icmp_imm(conversions::signed_comparison(operator), order, 0);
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
