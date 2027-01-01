//! Lowers the built-in functions of numbers: reading, converting, wrapping, bits, and floats.

use asterion_abi::RuntimeFunction;
use asterion_core::{
    BitOperation as CoreBitOperation, BuiltIn, CountOperation, Float,
    FloatOperation as CoreFloatOperation, Integer, Number, Ty, WholeOperation, WrappingOperation,
};

use crate::code::expressions;
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::types;
use asterion_mir::{BitOperator, CountOperator, FloatOperator, LocalId, Operator, Value};

impl Lowering<'_, '_> {
    /// A function of numbers.
    pub(crate) fn number_built_in(
        &mut self,
        function: BuiltIn,
        values: &[Valued],
    ) -> Lowered<Valued> {
        if matches!(function, BuiltIn::Fits(_) | BuiltIn::Read(_)) {
            return self.read_built_in(function, values);
        }
        if matches!(
            function,
            BuiltIn::Convert(..)
                | BuiltIn::Narrow(..)
                | BuiltIn::Count(..)
                | BuiltIn::Whole(WholeOperation::Wrapping(..), ..)
                | BuiltIn::Bits(..)
        ) {
            return self.convert_built_in(function, values);
        }
        if matches!(
            function,
            BuiltIn::Whole(
                WholeOperation::Checked(..) | WholeOperation::Saturating(..),
                _
            )
        ) {
            return self.bounded_built_in(function, values);
        }
        if matches!(
            function,
            BuiltIn::Whole(WholeOperation::Pow | WholeOperation::TryPow, _)
        ) {
            return self.power_built_in(function, values);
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
            let value = Value::Runtime(RuntimeFunction::Fits, vec![text.local()?, code]);
            return self.assign("fits", Ty::Bool, value);
        }
        let BuiltIn::Read(number) = function else {
            return Err(Problem::Broken("a reading function that is not one"));
        };
        let runtime = match number {
            Number::Integer(_) => RuntimeFunction::ReadInteger,
            Number::Float(_) => RuntimeFunction::ReadFloat,
        };
        let code = self.number_code(number)?;
        let value = Value::Runtime(runtime, vec![text.local()?, code]);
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
                operand: value.local()?,
            };
            return self.assign("converted", expressions::number_ty(to), converted);
        }
        if let BuiltIn::Narrow(from, to) = function {
            let value = first_argument(values)?.local()?;
            let to = Number::Integer(to);
            // A whole number that fits is the same word in each type.
            let converted = match from {
                Number::Integer(_) => Value::Copy(value),
                Number::Float(_) => Value::Convert {
                    from: types::number_type(from),
                    to: types::number_type(to),
                    operand: value,
                },
            };
            return self.assign("converted", expressions::number_ty(to), converted);
        }
        if let BuiltIn::Count(operation, integer) = function {
            let value = first_argument(values)?.local()?;
            let operator = match operation {
                CountOperation::Ones => CountOperator::Ones,
                CountOperation::LeadingZeros => CountOperator::LeadingZeros,
                CountOperation::TrailingZeros => CountOperator::TrailingZeros,
            };
            let count = Value::Count {
                operator,
                number: types::number_type(Number::Integer(integer)),
                operand: value,
            };
            return self.assign("count", Ty::Integer(Integer::Usize), count);
        }
        self.wrapping_or_bits(function, values)
    }

    /// Wrapping arithmetic and operations on bits (TYP-43, TYP-48).
    fn wrapping_or_bits(&mut self, function: BuiltIn, values: &[Valued]) -> Lowered<Valued> {
        if let BuiltIn::Whole(WholeOperation::Wrapping(operation), integer) = function {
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
                left: left.local()?,
                right: right.local()?,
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
                left: left.local()?,
                right: right.local()?,
            };
            return self.assign("bits", expressions::number_ty(number), value);
        }
        Err(Problem::Broken("a conversion function that is not one"))
    }

    /// The local with the code of a type of numbers.
    fn number_code(&mut self, number: Number) -> Lowered<LocalId> {
        let code = types::number_type(number).code();
        self.number(Ty::Unit, code)?.local()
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
                operand: operand.local()?,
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
            // Every number is a word with its bits.
            return self.assign("bits", result, Value::Copy(operand.local()?));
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
        let function = match operation {
            CoreFloatOperation::Sin => RuntimeFunction::FloatSin,
            CoreFloatOperation::Cos => RuntimeFunction::FloatCos,
            CoreFloatOperation::Tan => RuntimeFunction::FloatTan,
            CoreFloatOperation::Exp => RuntimeFunction::FloatExp,
            CoreFloatOperation::Ln => RuntimeFunction::FloatLn,
            CoreFloatOperation::Log2 => RuntimeFunction::FloatLog2,
            CoreFloatOperation::Log10 => RuntimeFunction::FloatLog10,
            CoreFloatOperation::Asin => RuntimeFunction::FloatAsin,
            CoreFloatOperation::Acos => RuntimeFunction::FloatAcos,
            CoreFloatOperation::Atan => RuntimeFunction::FloatAtan,
            CoreFloatOperation::Pow => RuntimeFunction::FloatPow,
            CoreFloatOperation::Atan2 => RuntimeFunction::FloatAtan2,
            CoreFloatOperation::Hypot => RuntimeFunction::FloatHypot,
            CoreFloatOperation::Sqrt
            | CoreFloatOperation::Abs
            | CoreFloatOperation::Floor
            | CoreFloatOperation::Ceil
            | CoreFloatOperation::Trunc
            | CoreFloatOperation::Round
            | CoreFloatOperation::IsNan
            | CoreFloatOperation::IsFinite
            | CoreFloatOperation::ToBits
            | CoreFloatOperation::FromBits => {
                return Err(Problem::Broken("a float function that is done elsewhere"));
            }
        };
        // Some have a second number.
        let others = values
            .iter()
            .skip(1)
            .map(Valued::local)
            .collect::<Lowered<Vec<_>>>()?;
        let arguments = [value.local()?].into_iter().chain(others).chain([code]);
        let arguments = arguments.collect();
        self.assign(
            "float",
            expressions::number_ty(number),
            Value::Runtime(function, arguments),
        )
    }
}

/// A floating-point operation that a few machine instructions do, if it is one.
fn inline_float(operation: CoreFloatOperation) -> Option<FloatOperator> {
    match operation {
        CoreFloatOperation::Sqrt => Some(FloatOperator::Sqrt),
        CoreFloatOperation::Abs => Some(FloatOperator::Abs),
        CoreFloatOperation::Floor => Some(FloatOperator::Floor),
        CoreFloatOperation::Ceil => Some(FloatOperator::Ceil),
        CoreFloatOperation::Trunc => Some(FloatOperator::Trunc),
        CoreFloatOperation::Round => Some(FloatOperator::Round),
        CoreFloatOperation::IsNan => Some(FloatOperator::IsNan),
        CoreFloatOperation::IsFinite => Some(FloatOperator::IsFinite),
        CoreFloatOperation::Pow
        | CoreFloatOperation::Sin
        | CoreFloatOperation::Cos
        | CoreFloatOperation::Tan
        | CoreFloatOperation::Exp
        | CoreFloatOperation::Ln
        | CoreFloatOperation::Log2
        | CoreFloatOperation::Log10
        | CoreFloatOperation::Asin
        | CoreFloatOperation::Acos
        | CoreFloatOperation::Atan
        | CoreFloatOperation::Atan2
        | CoreFloatOperation::Hypot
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
