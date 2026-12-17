//! Operators.

use asterion_core::{Arithmetic, Arm, Comparison, Effects, Expr, Literal, Number, Pattern, Ty};
use asterion_diag::ErrorReported;
use asterion_resolve::{BinaryOperator, ExprId, Primitive, UnaryOperator};

use crate::code::expressions;
use crate::code::lowering::Lowering;
use crate::code::types;

/// What an operator does in Core.
enum Operation {
    Arithmetic(Arithmetic),
    Compare(Comparison),
    And,
    Or,
    Range,
}

/// How two values are compared, and their type.
struct Compared {
    operator: Comparison,
    ty: Ty,
}

impl From<BinaryOperator> for Operation {
    fn from(operator: BinaryOperator) -> Self {
        match operator {
            BinaryOperator::Or => Self::Or,
            BinaryOperator::And => Self::And,
            BinaryOperator::Equal => Self::Compare(Comparison::Equal),
            BinaryOperator::NotEqual => Self::Compare(Comparison::NotEqual),
            BinaryOperator::Less => Self::Compare(Comparison::Less),
            BinaryOperator::LessOrEqual => Self::Compare(Comparison::LessOrEqual),
            BinaryOperator::Greater => Self::Compare(Comparison::Greater),
            BinaryOperator::GreaterOrEqual => Self::Compare(Comparison::GreaterOrEqual),
            BinaryOperator::Range | BinaryOperator::RangeInclusive => Self::Range,
            BinaryOperator::Add => Self::Arithmetic(Arithmetic::Add),
            BinaryOperator::Subtract => Self::Arithmetic(Arithmetic::Subtract),
            BinaryOperator::Multiply => Self::Arithmetic(Arithmetic::Multiply),
            BinaryOperator::Divide => Self::Arithmetic(Arithmetic::Divide),
            BinaryOperator::Remainder => Self::Arithmetic(Arithmetic::Remainder),
        }
    }
}

impl Lowering<'_, '_> {
    pub(crate) fn binary(
        &mut self,
        id: ExprId,
        operator: BinaryOperator,
        left: ExprId,
        right: ExprId,
    ) -> Result<Expr, ErrorReported> {
        let first = self.expr(left)?;
        // [EXP-47]
        let (when_true, when_false) = match Operation::from(operator) {
            Operation::And => (self.expr(right)?, self.value(Literal::Bool(false))),
            Operation::Or => (self.value(Literal::Bool(true)), self.expr(right)?),
            Operation::Compare(operator) => {
                let right = self.expr(right)?;
                let ty = self.ty_of(left)?;
                return self.compare(id, Compared { operator, ty }, [first, right]);
            }
            Operation::Arithmetic(operator) => {
                let right = self.expr(right)?;
                if let Some(call) = self.operator_call(id, &[first, right])? {
                    return Ok(call);
                }
                return Ok(match self.number_type(left)? {
                    Some(ty) => Expr::Arithmetic {
                        operator,
                        ty,
                        left: first,
                        right,
                    },
                    None => self.expressions[first].clone(),
                });
            }
            Operation::Range => {
                // The start of the range never has a value, so nothing else runs.
                if self.code.checked.functions.get(&id).is_none() {
                    return Ok(self.expressions[first].clone());
                }
                let right = self.expr(right)?;
                let call = self.operator_call(id, &[first, right])?;
                let node = self.node(id);
                return call.ok_or_else(|| self.broken(node, "a range calls nothing"));
            }
        };
        Ok(self.choice(first, when_true, when_false))
    }

    /// The call that an operator stands for, unless its type is built in.
    // [TYP-23]
    pub(crate) fn operator_call(
        &mut self,
        id: ExprId,
        arguments: &[asterion_core::ExprId],
    ) -> Result<Option<Expr>, ErrorReported> {
        if self.code.checked.functions.get(&id).is_none() {
            return Ok(None);
        }
        Ok(Some(Expr::Call {
            used: self.used_function(id)?,
            arguments: arguments.into(),
            effects: Effects::none(),
        }))
    }

    /// Compares numbers directly, and calls a function of `Eq` or `Ord` for other types.
    // [TYP-23]
    fn compare(
        &mut self,
        id: ExprId,
        Compared { operator, ty }: Compared,
        [left, right]: [asterion_core::ExprId; 2],
    ) -> Result<Expr, ErrorReported> {
        let Some(call) = self.operator_call(id, &[left, right])? else {
            return match ty {
                Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::String | Ty::Unit => {
                    Ok(Expr::Compare {
                        operator,
                        ty,
                        left,
                        right,
                    })
                }
                // Code that never has a value ends before anything is compared.
                Ty::Never => Ok(self.expressions[left].clone()),
                Ty::Parameter(_)
                | Ty::Associated(_)
                | Ty::Named { .. }
                | Ty::Array(_)
                | Ty::Tuple(_)
                | Ty::Function { .. }
                | Ty::Row(_)
                | Ty::Effect { .. } => {
                    Err(self.broken(self.node(id), "it is not known how to compare this"))
                }
            };
        };
        // The result of `compare` that decides, and what it means.
        let (variant, when_found) = match operator {
            Comparison::Equal => return Ok(call),
            Comparison::NotEqual => return Ok(Expr::Not(self.expressions.alloc(call))),
            Comparison::Less => ("Less", true),
            Comparison::LessOrEqual => ("Greater", false),
            Comparison::Greater => ("Greater", true),
            Comparison::GreaterOrEqual => ("Less", false),
        };
        let found = Pattern::Fields {
            variant: Some(variant.to_owned()),
            fields: Box::default(),
        };
        let arms = [(found, when_found), (Pattern::Any, !when_found)];
        let arms = arms.map(|(pattern, value)| Arm {
            pattern: self.patterns.alloc(pattern),
            condition: None,
            value: self.value(Literal::Bool(value)),
        });
        Ok(Expr::Match {
            value: self.expressions.alloc(call),
            arms: arms.into(),
        })
    }

    pub(crate) fn unary(
        &mut self,
        id: ExprId,
        operator: UnaryOperator,
        operand: ExprId,
    ) -> Result<Expr, ErrorReported> {
        match operator {
            UnaryOperator::Not => Ok(Expr::Not(self.expr(operand)?)),
            UnaryOperator::Negate if self.code.checked.functions.get(&id).is_some() => {
                let operand = self.expr(operand)?;
                Ok(Expr::Call {
                    used: self.used_function(id)?,
                    arguments: [operand].into(),
                    effects: Effects::none(),
                })
            }
            UnaryOperator::Negate => {
                let content = &self.code.body.expressions[operand].content;
                let is_written = matches!(content, asterion_resolve::Expr::Literal(_));
                let ty = self.number_type(operand)?;
                let operand = self.expr(operand)?;
                // The smallest number of a type only fits together with its sign (GRM-17).
                if is_written && let Expr::Literal(literal) = &self.expressions[operand] {
                    return Ok(Expr::Literal(expressions::negative(literal.clone())));
                }
                Ok(match ty {
                    Some(ty) => Expr::Negate { ty, operand },
                    None => self.expressions[operand].clone(),
                })
            }
        }
    }

    /// The type of a number, or `None` if the code before the operator never returns.
    fn number_type(&mut self, id: ExprId) -> Result<Option<Number>, ErrorReported> {
        if let Some(asterion_check::Ty::Primitive(primitive)) = self.code.ty(id) {
            if *primitive == Primitive::Never {
                return Ok(None);
            }
            if let Some(number) = types::number(*primitive) {
                return Ok(Some(number));
            }
        }
        let node = self.node(id);
        Err(self.broken(node, "this is no number"))
    }

    pub(crate) fn value(&mut self, literal: Literal) -> asterion_core::ExprId {
        self.expressions.alloc(Expr::Literal(literal))
    }

    /// `if condition { when_true } else { when_false }` (EXP-17)
    pub(crate) fn choice(
        &mut self,
        condition: asterion_core::ExprId,
        when_true: asterion_core::ExprId,
        when_false: asterion_core::ExprId,
    ) -> Expr {
        let arms = [(true, when_true), (false, when_false)].map(|(literal, value)| Arm {
            pattern: self
                .patterns
                .alloc(Pattern::Literal(Literal::Bool(literal))),
            condition: None,
            value,
        });
        Expr::Match {
            value: condition,
            arms: arms.into(),
        }
    }
}
