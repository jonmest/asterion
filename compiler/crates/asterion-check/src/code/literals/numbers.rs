//! What is known of a number in the code, and whether it fits its type (LEX-13, LEX-14).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{BinaryOperator, Expr, ExprId, Literal, Primitive, Sign};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::literals::generic::Written;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// A number in the code, whose type may not be known yet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Number {
    pub(super) value: Value,
    pub(super) ty: TyId,
    pub(super) node: NodeId,
    pub(super) written: Written,
}

/// `/` or `%` with the number zero on its right, of a type that is not known yet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ZeroDivision {
    ty: TyId,
    operator: BinaryOperator,
    node: NodeId,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Value {
    Integer(i128),
    Float(Symbol),
}

impl Checker<'_, '_> {
    pub(crate) fn literal(
        &mut self,
        literal: Literal,
        sign: Sign,
        node: NodeId,
        written: Written,
    ) -> TyId {
        let types = &mut self.unifier.types;
        let (value, suffix, kind) = match literal {
            Literal::Char(_) => return types.primitive(Primitive::Char),
            Literal::String(_) => return types.primitive(Primitive::String),
            Literal::Bool(_) => return types.primitive(Primitive::Bool),
            Literal::Integer { value, suffix } => {
                let value = match sign {
                    Sign::Plus => i128::from(value),
                    Sign::Minus => -i128::from(value),
                };
                (Value::Integer(value), suffix, VariableKind::Integer)
            }
            Literal::Float { digits, suffix } => {
                (Value::Float(digits), suffix, VariableKind::Float)
            }
        };
        let ty = match suffix {
            Some(suffix) => types.primitive(suffix),
            None => self.unifier.variable(kind, Origin::Literal, node),
        };
        self.numbers.push(Number {
            value,
            ty,
            node,
            written,
        });
        ty
    }

    pub(crate) fn check_numbers(&mut self) {
        for number in mem::take(&mut self.numbers) {
            if let &Ty::Param(parameter) = self.unifier.get(number.ty) {
                self.generic_number(number, parameter);
                continue;
            }
            let &Ty::Primitive(ty) = self.unifier.get(number.ty) else {
                continue;
            };
            let Some(message) = self.problem(number.value, ty) else {
                continue;
            };
            self.report(Report::new(
                SpecRule::LEX_13,
                self.place(number.node),
                message,
            ));
        }
    }

    /// Notes a `/` or `%` whose right side is the number zero, as in `total / 0`. Whether it is a
    /// division of whole numbers is checked when the type is known.
    pub(crate) fn note_zero_divisor(
        &mut self,
        operator: BinaryOperator,
        right: ExprId,
        ty: TyId,
        node: NodeId,
    ) {
        let is_division = matches!(operator, BinaryOperator::Divide | BinaryOperator::Remainder);
        let content = &self.body.expressions[right].content;
        if is_division && matches!(content, Expr::Literal(Literal::Integer { value: 0, .. })) {
            self.zero_divisions
                .push(ZeroDivision { ty, operator, node });
        }
    }

    // [TYP-64]
    pub(crate) fn check_zero_divisions(&mut self) {
        for ZeroDivision { ty, operator, node } in mem::take(&mut self.zero_divisions) {
            let is_whole = if let Ty::Param(parameter) = self.unifier.get(ty) {
                self.is_whole(*parameter)
            } else {
                matches!(self.unifier.get(ty), Ty::Primitive(primitive)
                    if primitive.integer_range().is_some())
            };
            if !is_whole {
                continue;
            }
            let (word, safe) = if operator == BinaryOperator::Divide {
                ("divides", "try_div")
            } else {
                ("takes the remainder", "try_rem")
            };
            let message = format!("this {word} by zero, so it always stops the program");
            let note = format!("`{safe}` gives `None` for a divisor of zero");
            let report = Report::new(SpecRule::TYP_64, self.place(node), message).note(note);
            self.diagnostics.warning(report);
        }
    }

    // [EXP-52]
    pub(crate) fn check_position_in_array(
        &mut self,
        array: ExprId,
        position: ExprId,
        node: NodeId,
    ) {
        let Expr::List {
            elements,
            rest: None,
        } = &self.body.expressions[array].content
        else {
            return;
        };
        let Expr::Literal(Literal::Integer { value, .. }) = self.body.expressions[position].content
        else {
            return;
        };
        let length = elements.len();
        if usize::try_from(value).is_ok_and(|value| value < length) {
            return;
        }
        let count = match length {
            0 => "no elements".to_owned(),
            1 => "1 element".to_owned(),
            _ => format!("{length} elements"),
        };
        let message = format!("this array has {count}, so there is no element at position {value}");
        let safe = format!("`get({value})` gives `None` for a position that is not in the array");
        let report = Report::new(SpecRule::EXP_52, self.place(node), message).note(safe);
        self.diagnostics.warning(report);
    }

    fn problem(&self, value: Value, ty: Primitive) -> Option<String> {
        let name = ty.name();
        match value {
            Value::Integer(value) if ty.is_float() => (!is_exact(value, ty)).then(|| {
                let largest = 1_u64 << whole_digits(ty);
                format!(
                    "`{name}` does not have the number `{value}`, because it skips some whole numbers \
                     above {largest}"
                )
            }),
            Value::Integer(value) => {
                let outside = ty.outside(value)?;
                Some(format!("`{value}` is {outside}"))
            }
            Value::Float(digits) => {
                let digits = self.text(digits);
                let is_finite = if ty == Primitive::F32 {
                    digits.parse::<f32>().is_ok_and(f32::is_finite)
                } else {
                    digits.parse::<f64>().is_ok_and(f64::is_finite)
                };
                (!is_finite).then(|| format!("`{digits}` is too large for `{name}`"))
            }
        }
    }
}

/// How many binary digits a whole number can have so that a floating-point type has it in any case.
fn whole_digits(ty: Primitive) -> u32 {
    if ty == Primitive::F32 { 24 } else { 53 }
}

/// Whether a whole number is a value of a floating-point type.
pub(super) fn is_exact(value: i128, ty: Primitive) -> bool {
    let digits = whole_digits(ty);
    let value = value.unsigned_abs();
    let used = u128::BITS - value.leading_zeros();
    value == 0 || used - value.trailing_zeros() <= digits
}

#[cfg(test)]
mod tests {
    use super::{Primitive, is_exact};

    #[test]
    fn floats_hold_whole_numbers_with_few_digits() {
        assert!(is_exact(0, Primitive::F32));
        assert!(is_exact(-16_777_216, Primitive::F32));
        assert!(!is_exact(16_777_217, Primitive::F32));
        assert!(is_exact(16_777_218, Primitive::F32));
        assert!(is_exact(1 << 53, Primitive::F64));
        assert!(!is_exact((1 << 53) + 1, Primitive::F64));
    }
}
