//! Calculations with numbers with a point, and their order with `NaN` (TYP-47).

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_mir::{Comparison, LocalId, Operator};
use cranelift_codegen::ir::condcodes::FloatCC;
use cranelift_codegen::ir::types::{F32, F64, I32, I64};
use cranelift_codegen::ir::{InstBuilder, InstructionData, MemFlags, Value};

use super::translator::Translator;
use crate::numbers::Operands;
use crate::problem::Made;

impl Translator<'_, '_> {
    pub(crate) fn float_arithmetic(
        &mut self,
        operator: Operator,
        number: NumberType,
        operands: Operands<LocalId>,
    ) -> Made<Value> {
        let Operands { left, right } = operands;
        if operator == Operator::Remainder {
            let (left, right) = (self.get(left)?, self.get(right)?);
            let code = self.builder.ins().iconst(I64, number.code().cast_signed());
            return self.runtime(RuntimeFunction::FloatRemainder, &[left, right, code]);
        }
        let left = self.get_float(left, number)?;
        let right = self.get_float(right, number)?;
        Ok(match operator {
            Operator::Add => self.builder.ins().fadd(left, right),
            Operator::Subtract => self.builder.ins().fsub(left, right),
            Operator::Multiply => self.builder.ins().fmul(left, right),
            Operator::Divide | Operator::Remainder => self.builder.ins().fdiv(left, right),
        })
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

    /// Compares two numbers with a point. `NaN` equals itself and is greater than every other number (TYP-47).
    ///
    /// The comparisons of the machine say of two numbers that one is less, or that one of them is `NaN`. So `a < b` holds
    /// if they say one of both, and `a` is not `NaN`: if only `b` is, it is the greater one, and if both are, they are
    /// equal. The other orders are the same with the sides changed, or the opposite.
    pub(crate) fn compare_floats(
        &mut self,
        operator: Comparison,
        operands: Operands<Value>,
    ) -> Value {
        let result = self.compare_floats_flag(operator, operands);
        self.builder.ins().uextend(I64, result)
    }

    /// The comparison of two numbers with a point as an `I8` that a branch can test directly.
    pub(crate) fn compare_floats_flag(
        &mut self,
        operator: Comparison,
        operands: Operands<Value>,
    ) -> Value {
        let Operands { left, right } = operands;
        match operator {
            Comparison::Equal => self.equal_floats(left, right),
            Comparison::NotEqual => {
                let equal = self.equal_floats(left, right);
                self.builder.ins().bxor_imm(equal, 1)
            }
            Comparison::Less => self.less_float(left, right),
            Comparison::Greater => self.less_float(right, left),
            Comparison::GreaterOrEqual => {
                let less = self.less_float(left, right);
                self.builder.ins().bxor_imm(less, 1)
            }
            Comparison::LessOrEqual => {
                let greater = self.less_float(right, left);
                self.builder.ins().bxor_imm(greater, 1)
            }
        }
    }

    fn less_float(&mut self, left: Value, right: Value) -> Value {
        if self.is_known_number(left) {
            let condition = FloatCC::UnorderedOrLessThan;
            return self.builder.ins().fcmp(condition, left, right);
        }
        if self.is_known_number(right) {
            // Then the comparison is unordered only if the left one is `NaN`, which is not less.
            return self.builder.ins().fcmp(FloatCC::LessThan, left, right);
        }
        let less = FloatCC::UnorderedOrLessThan;
        let less = self.builder.ins().fcmp(less, left, right);
        let is_number = self.builder.ins().fcmp(FloatCC::Ordered, left, left);
        self.builder.ins().band(less, is_number)
    }

    fn equal_floats(&mut self, left: Value, right: Value) -> Value {
        let equal = self.builder.ins().fcmp(FloatCC::Equal, left, right);
        if self.is_known_number(left) || self.is_known_number(right) {
            return equal;
        }
        let left = self.builder.ins().fcmp(FloatCC::Unordered, left, left);
        let right = self.builder.ins().fcmp(FloatCC::Unordered, right, right);
        let both = self.builder.ins().band(left, right);
        self.builder.ins().bor(equal, both)
    }

    /// Whether a value is written in the code and is not `NaN`.
    fn is_known_number(&self, value: Value) -> bool {
        let data = &self.builder.func.dfg;
        let made = data.value_def(value).inst().map(|inst| data.insts[inst]);
        match made {
            Some(InstructionData::UnaryIeee32 { imm, .. }) => !imm.as_f32().is_nan(),
            Some(InstructionData::UnaryIeee64 { imm, .. }) => !imm.as_f64().is_nan(),
            _ => false,
        }
    }
}
