//! Operators. Until traits exist, they work only on types that are built in (TYP-23).

use asterion_resolve::{BinaryOperator, Expr, ExprId, Literal, Primitive, Sign, UnaryOperator};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::mismatch::{Because, Want};
use crate::types::{Ty, TyId};
use crate::written::not_supported;

/// Something that a type has to support.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Demand {
    ability: Ability,
    ty: TyId,
    node: NodeId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ability {
    Arithmetic,
    Negation,
    Equality,
    Order,
}

impl Checker<'_, '_> {
    pub(crate) fn binary(
        &mut self,
        operator: BinaryOperator,
        left: ExprId,
        right: ExprId,
        node: NodeId,
    ) -> TyId {
        let ability = match operator {
            BinaryOperator::Or | BinaryOperator::And => {
                let want = self.want_bool(Because::Logic);
                self.expr(left, Some(want));
                self.expr(right, Some(want));
                return want.ty;
            }
            BinaryOperator::Range | BinaryOperator::RangeInclusive => {
                return self.fail(SpecRule::EXP_19, node, not_supported("ranges are"));
            }
            BinaryOperator::Equal | BinaryOperator::NotEqual => Ability::Equality,
            BinaryOperator::Less
            | BinaryOperator::LessOrEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterOrEqual => Ability::Order,
            BinaryOperator::Add
            | BinaryOperator::Subtract
            | BinaryOperator::Multiply
            | BinaryOperator::Divide
            | BinaryOperator::Remainder => Ability::Arithmetic,
        };
        let ty = self.expr(left, None);
        let because = Because::Left(left);
        self.expr(right, Some(Want { ty, because }));
        self.demands.push(Demand { ability, ty, node });
        match ability {
            Ability::Arithmetic | Ability::Negation => ty,
            Ability::Equality | Ability::Order => self.unifier.types.primitive(Primitive::Bool),
        }
    }

    pub(crate) fn unary(&mut self, operator: UnaryOperator, operand: ExprId, node: NodeId) -> TyId {
        match operator {
            UnaryOperator::Not => {
                let want = self.want_bool(Because::Logic);
                self.expr(operand, Some(want))
            }
            UnaryOperator::Negate => {
                // [GRM-17]
                let ty = if let Expr::Literal(literal) = self.body.expressions[operand].content {
                    let ty = self.literal(literal, Sign::Minus, node);
                    self.record_expr(operand, ty);
                    if matches!(literal, Literal::Integer { .. } | Literal::Float { .. }) {
                        // Whether the type has negative numbers is part of the range check.
                        return ty;
                    }
                    ty
                } else {
                    self.expr(operand, None)
                };
                let ability = Ability::Negation;
                self.demands.push(Demand { ability, ty, node });
                ty
            }
        }
    }

    pub(crate) fn want_bool(&mut self, because: Because) -> Want {
        Want {
            ty: self.unifier.types.primitive(Primitive::Bool),
            because,
        }
    }

    pub(crate) fn check_demands(&mut self) {
        for Demand { ability, ty, node } in std::mem::take(&mut self.demands) {
            let content = self.unifier.get(ty);
            let is_supported = match content {
                Ty::Error(_) | Ty::Primitive(Primitive::Never) => true,
                Ty::Primitive(primitive) => ability.is_supported_by(*primitive),
                Ty::Named(..)
                | Ty::Param(_)
                | Ty::Tuple(_)
                | Ty::Function(..)
                | Ty::Variable(_) => false,
            };
            if is_supported {
                continue;
            }
            let is_built_in = matches!(content, Ty::Primitive(_) | Ty::Function(..));
            let name = self.writer().text(ty);
            let what = match ability {
                Ability::Arithmetic => "calculate with",
                Ability::Negation => "negate",
                Ability::Equality => "compare",
                Ability::Order => "order",
            };
            let message = if is_built_in {
                format!("it is not possible to {what} values of type `{name}`")
            } else {
                not_supported(&format!("operators for types such as `{name}` are"))
            };
            self.fail(SpecRule::TYP_23, node, message);
        }
    }
}

impl Ability {
    fn is_supported_by(self, ty: Primitive) -> bool {
        match self {
            Self::Arithmetic => ty.is_number(),
            Self::Negation => {
                let is_signed = |(smallest, _)| smallest < 0;
                ty.is_float() || ty.integer_range().is_some_and(is_signed)
            }
            Self::Equality => ty != Primitive::Never,
            Self::Order => ty.is_number() || matches!(ty, Primitive::Char | Primitive::String),
        }
    }
}
