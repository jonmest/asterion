//! Lowers the built-in functions of numbers: reading, converting, wrapping, bits, and floats.

use asterion_abi::RuntimeFunction;
use asterion_core::{
    BitOperation as CoreBitOperation, BuiltIn, Float, FloatOperation as CoreFloatOperation,
    Integer, Number, Ty, WrappingOperation,
};

use crate::code::expressions;
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::types;
use asterion_mir::LocalId;
use asterion_mir::{BitOperator, FloatOperator, Operator, Value};

impl Lowering<'_, '_> {
    /// A function of numbers.
    pub(super) fn number_built_in(
        &mut self,
        function: BuiltIn,
        values: &[Valued],
    ) -> Lowered<Valued> {
        if matches!(
            function,
            BuiltIn::Fits(_) | BuiltIn::Read(_) | BuiltIn::ReadFloat(_)
        ) {
            return self.read_built_in(function, values);
        }
        if matches!(
            function,
            BuiltIn::Convert(..)
                | BuiltIn::TryConvert(..)
                | BuiltIn::Wrapping(..)
                | BuiltIn::Bits(..)
        ) {
            return self.convert_built_in(function, values);
        }
        if let BuiltIn::Float(operation, float) = function {
            return self.float_operation(operation, float, values);
        }
        Err(Problem::Broken(
            "a built-in function that is not about numbers",
        ))
    }

    /// Reading a number from text, and checking its form (TYP-53).
    fn read_built_in(&mut self, function: BuiltIn, values: &[Valued]) -> Lowered<Valued> {
        let text = first_argument(values)?;
        if let BuiltIn::Fits(integer) = function {
            let code = self.number_code(Number::Integer(integer))?;
            let value = Value::Runtime(RuntimeFunction::Fits, vec![text.local, code]);
            return self.assign("fits", Ty::Bool, value);
        }
        let (number, runtime) = if let BuiltIn::Read(integer) = function {
            (Number::Integer(integer), RuntimeFunction::ReadInteger)
        } else if let BuiltIn::ReadFloat(float) = function {
            (Number::Float(float), RuntimeFunction::ReadFloat)
        } else {
            return Err(Problem::Broken("a reading function that is not one"));
        };
        let code = self.number_code(number)?;
        let value = Value::Runtime(runtime, vec![text.local, code]);
        self.assign("number", expressions::number_ty(number), value)
    }

    /// Converting a number, wrapping arithmetic, and the operations on bits (TYP-46, TYP-43,
    /// TYP-48).
    fn convert_built_in(&mut self, function: BuiltIn, values: &[Valued]) -> Lowered<Valued> {
        if let BuiltIn::Convert(from, to) = function {
            let value = first_argument(values)?;
            let converted = Value::Convert {
                from: types::number_type(from),
                to: types::number_type(to),
                operand: value.local,
            };
            return self.assign("converted", expressions::number_ty(to), converted);
        }
        if let BuiltIn::TryConvert(from, to) = function {
            let value = first_argument(values)?;
            let from_code = self.number_code(from)?;
            let to_code = self.number_code(to)?;
            let ty = self.option_type(expressions::number_ty(to))?;
            let arguments = vec![value.local, from_code, to_code];
            let runtime = Value::Runtime(RuntimeFunction::TryConvert, arguments);
            return self.assign("converted", ty, runtime);
        }
        self.wrapping_or_bits(function, values)
    }

    /// Wrapping arithmetic and operations on bits (TYP-43, TYP-48).
    fn wrapping_or_bits(&mut self, function: BuiltIn, values: &[Valued]) -> Lowered<Valued> {
        if let BuiltIn::Wrapping(operation, integer) = function {
            let left = values
                .first()
                .ok_or(Problem::Broken("wrapping without a number"))?;
            let right = values
                .get(1)
                .ok_or(Problem::Broken("wrapping without a second number"))?;
            let operator = match operation {
                WrappingOperation::Add => Operator::Add,
                WrappingOperation::Subtract => Operator::Subtract,
                WrappingOperation::Multiply => Operator::Multiply,
            };
            let number = Number::Integer(integer);
            let value = Value::Wrapping {
                operator,
                number: types::number_type(number),
                left: left.local,
                right: right.local,
            };
            return self.assign("wrapped", expressions::number_ty(number), value);
        }
        if let BuiltIn::Bits(operation, integer) = function {
            let left = values
                .first()
                .ok_or(Problem::Broken("bits without a number"))?;
            let right = values
                .get(1)
                .ok_or(Problem::Broken("bits without a second number"))?;
            let operator = match operation {
                CoreBitOperation::And => BitOperator::And,
                CoreBitOperation::Or => BitOperator::Or,
                CoreBitOperation::Xor => BitOperator::Xor,
                CoreBitOperation::ShiftLeft => BitOperator::ShiftLeft,
                CoreBitOperation::ShiftRight => BitOperator::ShiftRight,
            };
            let number = Number::Integer(integer);
            let value = Value::Bits {
                operator,
                number: types::number_type(number),
                left: left.local,
                right: right.local,
            };
            return self.assign("bits", expressions::number_ty(number), value);
        }
        Err(Problem::Broken("a conversion function that is not one"))
    }

    /// The local with the code of a type of numbers.
    fn number_code(&mut self, number: Number) -> Lowered<LocalId> {
        let code = types::number_type(number).code();
        Ok(self.number(Ty::Unit, code)?.local)
    }

    /// A function of a floating-point number.
    fn float_operation(
        &mut self,
        operation: CoreFloatOperation,
        float: Float,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let number = Number::Float(float);
        let ty = expressions::number_ty(number);
        let operand = first_argument(values)?;
        if let Some(operator) = inline_float(operation) {
            if values.len() != 1 {
                return Err(Problem::Broken("a function with two numbers"));
            }
            let result = if matches!(operator, FloatOperator::IsNan | FloatOperator::IsFinite) {
                Ty::Bool
            } else {
                ty
            };
            let value = Value::Float {
                operator,
                number: types::number_type(number),
                operand: operand.local,
            };
            return self.assign("float", result, value);
        }
        if matches!(
            operation,
            CoreFloatOperation::ToBits | CoreFloatOperation::FromBits
        ) {
            let result = match (operation, float) {
                (CoreFloatOperation::ToBits, Float::F64) => Ty::Integer(Integer::U64),
                (CoreFloatOperation::ToBits, Float::F32) => Ty::Integer(Integer::U32),
                _ => ty,
            };
            let value = Value::Runtime(RuntimeFunction::FloatBits, vec![operand.local]);
            return self.assign("bits", result, value);
        }
        self.runtime_float(operation, number, operand, values)
    }

    /// A floating-point function that the runtime library does (TYP-47).
    fn runtime_float(
        &mut self,
        operation: CoreFloatOperation,
        number: Number,
        value: &Valued,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let code = self.number_code(number)?;
        let (function, arguments) = match operation {
            CoreFloatOperation::Round => (RuntimeFunction::FloatRound, vec![value.local, code]),
            CoreFloatOperation::Sin => (RuntimeFunction::FloatSin, vec![value.local, code]),
            CoreFloatOperation::Cos => (RuntimeFunction::FloatCos, vec![value.local, code]),
            CoreFloatOperation::Tan => (RuntimeFunction::FloatTan, vec![value.local, code]),
            CoreFloatOperation::Exp => (RuntimeFunction::FloatExp, vec![value.local, code]),
            CoreFloatOperation::Ln => (RuntimeFunction::FloatLn, vec![value.local, code]),
            CoreFloatOperation::Pow => {
                let power = values
                    .get(1)
                    .ok_or(Problem::Broken("a power without its exponent"))?;
                (
                    RuntimeFunction::FloatPow,
                    vec![value.local, power.local, code],
                )
            }
            CoreFloatOperation::Sqrt
            | CoreFloatOperation::Abs
            | CoreFloatOperation::Floor
            | CoreFloatOperation::Ceil
            | CoreFloatOperation::Trunc
            | CoreFloatOperation::IsNan
            | CoreFloatOperation::IsFinite
            | CoreFloatOperation::ToBits
            | CoreFloatOperation::FromBits => {
                return Err(Problem::Broken("a float function that is done elsewhere"));
            }
        };
        self.assign(
            "float",
            expressions::number_ty(number),
            Value::Runtime(function, arguments),
        )
    }
}

/// A floating-point operation with a machine instruction, if it has one.
fn inline_float(operation: CoreFloatOperation) -> Option<FloatOperator> {
    match operation {
        CoreFloatOperation::Sqrt => Some(FloatOperator::Sqrt),
        CoreFloatOperation::Abs => Some(FloatOperator::Abs),
        CoreFloatOperation::Floor => Some(FloatOperator::Floor),
        CoreFloatOperation::Ceil => Some(FloatOperator::Ceil),
        CoreFloatOperation::Trunc => Some(FloatOperator::Trunc),
        CoreFloatOperation::IsNan => Some(FloatOperator::IsNan),
        CoreFloatOperation::IsFinite => Some(FloatOperator::IsFinite),
        CoreFloatOperation::Pow
        | CoreFloatOperation::Round
        | CoreFloatOperation::Sin
        | CoreFloatOperation::Cos
        | CoreFloatOperation::Tan
        | CoreFloatOperation::Exp
        | CoreFloatOperation::Ln
        | CoreFloatOperation::ToBits
        | CoreFloatOperation::FromBits => None,
    }
}

/// The one argument of a built-in function.
fn first_argument(values: &[Valued]) -> Lowered<&Valued> {
    values
        .first()
        .ok_or(Problem::Broken("a function without its argument"))
}
