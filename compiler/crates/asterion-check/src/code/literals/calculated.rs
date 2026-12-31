//! Calculations with whole numbers that are all written in the code (TYP-106).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{BinaryOperator, Expr, ExprId, Literal, Primitive, UnaryOperator};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::ty::{Ty, TyId};

/// A calculation with numbers of the code only, of a type that is not known yet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Calculation {
    ty: TyId,
    left: i128,
    right: i128,
    /// What comes out, before anybody asks whether it fits.
    result: i128,
    node: NodeId,
}

impl Checker<'_, '_> {
    /// Notes a calculation such as `1000 * 60`, if both sides are numbers of the code or calculations with
    /// such numbers. Whether it fits is checked when the type is known.
    pub(crate) fn note_calculation(
        &mut self,
        operator: BinaryOperator,
        [left, right]: [ExprId; 2],
        ty: TyId,
        node: NodeId,
    ) {
        let (Some(left), Some(right)) = (self.number_in_code(left), self.number_in_code(right))
        else {
            return;
        };
        if let Some(result) = calculated(operator, left, right) {
            self.calculations.push(Calculation {
                ty,
                left,
                right,
                result,
                node,
            });
        }
    }

    /// The number that code stands for in which only numbers are written. `None` for any other code, and for
    /// more than an `i128` holds.
    fn number_in_code(&self, id: ExprId) -> Option<i128> {
        let content = &self.body.expressions[id].content;
        if let Expr::Literal(Literal::Integer { value, .. }) = *content {
            return Some(i128::from(value));
        }
        if let Expr::Unary {
            operator: UnaryOperator::Negate,
            operand,
        } = *content
        {
            return self.number_in_code(operand)?.checked_neg();
        }
        let Expr::Binary {
            operator,
            left,
            right,
        } = *content
        else {
            return None;
        };
        let left = self.number_in_code(left)?;
        calculated(operator, left, self.number_in_code(right)?)
    }

    /// Warns about the calculations whose result does not fit their type. If a part of one does not fit, only
    /// that part has the warning.
    // [TYP-106]
    pub(crate) fn check_calculations(&mut self) {
        for calculation in mem::take(&mut self.calculations) {
            let Ty::Primitive(primitive) = *self.unifier.get(calculation.ty) else {
                continue;
            };
            let Some(range) = primitive.integer_range() else {
                continue;
            };
            let is_first = range.contains(&calculation.left) && range.contains(&calculation.right);
            if !is_first || range.contains(&calculation.result) {
                continue;
            }
            let (name, result) = (primitive.name(), calculation.result);
            let message = format!(
                "this is {result}, which does not fit `{name}`, so it always stops the program"
            );
            let (smallest, largest) = (range.start(), range.end());
            let report = Report::new(SpecRule::TYP_106, self.place(calculation.node), message);
            let report = report.note(format!("`{name}` goes from {smallest} to {largest}"));
            let report = if primitive == Primitive::I32 {
                report.note("for a larger type, write it at the first number, as in `1000i64 * 60`")
            } else {
                report
            };
            self.diagnostics.warning(report);
        }
    }
}

/// What a calculation gives, or `None` for another operator and for a division by zero.
fn calculated(operator: BinaryOperator, left: i128, right: i128) -> Option<i128> {
    match operator {
        BinaryOperator::Add => left.checked_add(right),
        BinaryOperator::Subtract => left.checked_sub(right),
        BinaryOperator::Multiply => left.checked_mul(right),
        BinaryOperator::Divide => left.checked_div(right),
        BinaryOperator::Remainder => left.checked_rem(right),
        BinaryOperator::Or
        | BinaryOperator::And
        | BinaryOperator::Equal
        | BinaryOperator::NotEqual
        | BinaryOperator::Less
        | BinaryOperator::LessOrEqual
        | BinaryOperator::Greater
        | BinaryOperator::GreaterOrEqual
        | BinaryOperator::Range
        | BinaryOperator::RangeInclusive => None,
    }
}
