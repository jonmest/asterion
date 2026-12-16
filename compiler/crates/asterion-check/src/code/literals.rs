//! Literals, and whether numbers fit their types (LEX-13, LEX-14).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{Literal, Primitive, Sign};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// A number in the code, whose type may not be known yet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Number {
    value: Value,
    ty: TyId,
    node: NodeId,
}

#[derive(Debug, Clone, Copy)]
enum Value {
    Integer(i128),
    Float(Symbol),
}

impl Checker<'_, '_> {
    pub(crate) fn literal(&mut self, literal: Literal, sign: Sign, node: NodeId) -> TyId {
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
        self.numbers.push(Number { value, ty, node });
        ty
    }

    pub(crate) fn check_numbers(&mut self) {
        for number in mem::take(&mut self.numbers) {
            let &Ty::Primitive(ty) = self.unifier.get(number.ty) else {
                continue;
            };
            let Some(message) = self.problem(number.value, ty) else {
                continue;
            };
            let mut report = Report::new(SpecRule::LEX_13, self.place(number.node), message);
            if let Some(range) = ty.integer_range() {
                let (name, smallest, largest) = (ty.name(), range.start(), range.end());
                report = report.note(format!("`{name}` goes from {smallest} to {largest}"));
            }
            self.report(report);
        }
    }

    fn problem(&self, value: Value, ty: Primitive) -> Option<String> {
        let name = ty.name();
        let fits = match value {
            Value::Integer(value) => match ty.integer_range() {
                Some(range) => range.contains(&value),
                None if is_exact(value, ty) => true,
                None => return Some(format!("`{name}` cannot represent this number exactly")),
            },
            Value::Float(digits) => {
                let digits = self.text(digits);
                if ty == Primitive::F32 {
                    digits.parse::<f32>().is_ok_and(f32::is_finite)
                } else {
                    digits.parse::<f64>().is_ok_and(f64::is_finite)
                }
            }
        };
        (!fits).then(|| format!("this number does not fit `{name}`"))
    }
}

/// Whether a whole number is a value of a floating-point type.
fn is_exact(value: i128, ty: Primitive) -> bool {
    let digits = if ty == Primitive::F32 { 24 } else { 53 };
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
