//! The printed form of the values that calculate with numbers.

use crate::print;
use crate::tree::LocalId;
use crate::values::{
    BitOperator, Compared, Comparison, CountOperator, FloatOperator, Operator, Unfit, Value,
};

/// Arithmetic, comparisons, and the other operations on numbers.
pub(crate) fn calculation(value: &Value) -> String {
    match value {
        Value::Negate {
            number,
            operand,
            unfit,
        } => format!(
            "{}negate {} {}",
            quietly(*unfit),
            number.name(),
            print::local(*operand)
        ),
        Value::Float {
            operator,
            number,
            operand,
        } => format!(
            "{} {} {}",
            float_name(*operator),
            number.name(),
            print::local(*operand)
        ),
        Value::Count {
            operator,
            number,
            operand,
        } => format!(
            "{} {} {}",
            count_name(*operator),
            number.name(),
            print::local(*operand)
        ),
        Value::Convert { from, to, operand } => {
            let printed = format!("{} {} {}", from.name(), to.name(), print::local(*operand));
            format!("convert {printed}")
        }
        Value::Arithmetic { .. }
        | Value::Wrapping { .. }
        | Value::Bits { .. }
        | Value::Compare { .. } => pair(value),
        Value::Copy(_)
        | Value::Number(_)
        | Value::Absent
        | Value::Static(_)
        | Value::Global(_)
        | Value::Not(_)
        | Value::Call(..)
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::ArrayWide { .. }
        | Value::Field(..)
        | Value::Further(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::ElementWide { .. }
        | Value::Types(_)
        | Value::Token(_) => String::new(),
    }
}

/// The operations with two operands.
fn pair(value: &Value) -> String {
    match value {
        Value::Arithmetic {
            operator,
            number,
            left,
            right,
            unfit,
        } => {
            let name = format!("{}{}", quietly(*unfit), operator_name(*operator));
            two(&name, number.name(), *left, *right)
        }
        Value::Wrapping {
            operator,
            number,
            left,
            right,
        } => {
            let name = format!("wrapping {}", operator_name(*operator));
            two(&name, number.name(), *left, *right)
        }
        Value::Bits {
            operator,
            number,
            left,
            right,
        } => two(bit_name(*operator), number.name(), *left, *right),
        Value::Compare {
            operator,
            compared,
            left,
            right,
        } => {
            let name = format!("compare {}", comparison_name(*operator));
            two(&name, compared_name(*compared), *left, *right)
        }
        Value::Copy(_)
        | Value::Number(_)
        | Value::Absent
        | Value::Static(_)
        | Value::Global(_)
        | Value::Negate { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Float { .. }
        | Value::Count { .. }
        | Value::Call(..)
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::ArrayWide { .. }
        | Value::Field(..)
        | Value::Further(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::ElementWide { .. }
        | Value::Types(_)
        | Value::Token(_) => String::new(),
    }
}

fn quietly(unfit: Unfit) -> &'static str {
    match unfit {
        Unfit::Panics(_) => "",
        Unfit::Stops => "quietly ",
    }
}

/// An operation with two operands of a type.
fn two(name: &str, ty: &str, left: LocalId, right: LocalId) -> String {
    format!("{name} {ty} {} {}", print::local(left), print::local(right))
}

fn operator_name(operator: Operator) -> &'static str {
    match operator {
        Operator::Add => "add",
        Operator::Subtract => "subtract",
        Operator::Multiply => "multiply",
        Operator::Divide => "divide",
        Operator::Remainder => "remainder",
    }
}

fn bit_name(operator: BitOperator) -> &'static str {
    match operator {
        BitOperator::And => "and",
        BitOperator::Or => "or",
        BitOperator::Xor => "xor",
        BitOperator::ShiftLeft => "shift-left",
        BitOperator::ShiftRight => "shift-right",
    }
}

fn float_name(operator: FloatOperator) -> &'static str {
    match operator {
        FloatOperator::Sqrt => "sqrt",
        FloatOperator::Abs => "abs",
        FloatOperator::Floor => "floor",
        FloatOperator::Ceil => "ceil",
        FloatOperator::Trunc => "trunc",
        FloatOperator::Round => "round",
        FloatOperator::IsNan => "is-nan",
        FloatOperator::IsFinite => "is-finite",
    }
}

fn count_name(operator: CountOperator) -> &'static str {
    match operator {
        CountOperator::Ones => "count-ones",
        CountOperator::LeadingZeros => "leading-zeros",
        CountOperator::TrailingZeros => "trailing-zeros",
    }
}

fn comparison_name(comparison: Comparison) -> &'static str {
    match comparison {
        Comparison::Equal => "equal",
        Comparison::NotEqual => "not-equal",
        Comparison::Less => "less",
        Comparison::LessOrEqual => "less-or-equal",
        Comparison::Greater => "greater",
        Comparison::GreaterOrEqual => "greater-or-equal",
    }
}

fn compared_name(compared: Compared) -> &'static str {
    match compared {
        Compared::Number(number) => number.name(),
        Compared::Word => "word",
        Compared::Text => "text",
    }
}
