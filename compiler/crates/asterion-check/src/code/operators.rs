//! Operators. Until traits exist, they work only on types that are built in (TYP-23).

use std::mem;

use asterion_diag::{Hint, Report};
use asterion_resolve::{BinaryOperator, Expr, ExprId, Literal, Primitive, Sign, UnaryOperator};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::written;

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
                return self.fail(SpecRule::EXP_19, node, written::not_supported("ranges are"));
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
        if self.unifier.kind(ty).is_none()
            && let Err(error) = self.demand(Demand { ability, ty, node })
        {
            // One message is enough, so the right side may be anything.
            self.expr(right, None);
            return error;
        }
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

    /// Checks operators whose types were not known at first.
    pub(crate) fn check_demands(&mut self) {
        for demand in mem::take(&mut self.demands) {
            let _is_reported = self.demand(demand);
        }
    }

    /// Reports an operator that does not work for a type, and returns the type of the error.
    fn demand(&mut self, Demand { ability, ty, node }: Demand) -> Result<(), TyId> {
        let content = self.unifier.get(ty);
        let is_supported = match content {
            Ty::Error(_) | Ty::Primitive(Primitive::Never) => true,
            Ty::Primitive(primitive) => ability.is_supported_by(*primitive),
            Ty::Named(..)
            | Ty::Param(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_) => false,
        };
        if is_supported {
            return Ok(());
        }
        let is_built_in = matches!(content, Ty::Primitive(_) | Ty::Function(_));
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
            written::not_supported(&format!("operators for types such as `{name}` are"))
        };

        let is_text = matches!(content, Ty::Primitive(Primitive::String));
        let mut report = Report::new(SpecRule::TYP_23, self.place(node), message);
        if is_text && ability == Ability::Arithmetic {
            report = report.hint(Hint {
                message: "to join text, write `\"${a}${b}\"`".to_owned(),
                edits: Vec::new(),
            });
        }

        let error = self.report(report);
        Err(self.poison(error))
    }
}

impl Ability {
    fn is_supported_by(self, ty: Primitive) -> bool {
        match self {
            Self::Arithmetic => ty.is_number(),
            Self::Negation => {
                let range = ty.integer_range();
                ty.is_float() || range.is_some_and(|range| *range.start() < 0)
            }
            Self::Equality => ty != Primitive::Never,
            Self::Order => ty.is_number() || matches!(ty, Primitive::Char | Primitive::String),
        }
    }
}
