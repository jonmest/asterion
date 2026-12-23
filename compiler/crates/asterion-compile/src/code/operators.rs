//! Operators.

use asterion_check::Placed;
use asterion_core::{
    Arithmetic, Arm, Comparison, Effects, Expr, Literal, Number, Pattern, Step, Ty, VariableId,
};
use asterion_diag::ErrorReported;
use asterion_resolve::{
    Argument, BinaryOperator, ExprId, PackageId, Primitive, Sign, UnaryOperator,
};
use asterion_span::Anchor;

use crate::code::expressions;
use crate::code::lowering::Lowering;
use crate::code::types;

/// The most characters of a place and its code that `echo` shows.
const ECHO: usize = 90;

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

/// A comparison of two values that are kept in variables.
struct KeptComparison {
    /// Keep the values.
    steps: Vec<Step>,
    condition: asterion_core::ExprId,
    values: [VariableId; 2],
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
                        place: self.place_of(id),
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

    /// `assert(condition)`, which calls a function that says which assertion it is if the
    /// condition is false, and for a comparison also what the values are (MOD-23). And
    /// `panic(message)`, which calls one that also says where it is (MODE-26).
    pub(crate) fn placed(
        &mut self,
        id: ExprId,
        placed: &Placed,
        arguments: &[Argument],
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let [argument] = arguments else {
            return Err(self.broken(node, "this call has one argument"));
        };
        let anchor = Anchor {
            item: self.code.item,
            node,
        };
        let file = self.code.project.file(anchor.item.file);
        let place = match placed {
            Placed::Panic(_) => file.line(anchor),
            Placed::Assertion(_) | Placed::Comparison(_) => file.place(anchor),
            Placed::Library(_) => None,
        };
        let place =
            place.ok_or_else(|| self.broken(node, "the place of this call is not known"))?;
        let place = self.value(Literal::String(place));
        let called = self.used(placed.function(), node)?;
        let value = argument.value;
        let content = &self.code.body.expressions[value].content;
        let (steps, condition, arguments) = match (placed, content) {
            (Placed::Panic(_), _) => {
                return Ok(Expr::Call {
                    used: called,
                    arguments: [place, self.expr(value)?].into(),
                    effects: Effects::none(),
                });
            }
            (
                Placed::Comparison(_),
                &asterion_resolve::Expr::Binary {
                    operator,
                    left,
                    right,
                },
            ) => {
                let compared = self.kept_comparison(value, operator, [left, right])?;
                let [left, right] = compared.values.map(|value| self.variable_value(value));
                (compared.steps, compared.condition, vec![place, left, right])
            }
            (Placed::Comparison(_) | Placed::Assertion(_), _) => {
                (Vec::new(), self.expr(value)?, vec![place])
            }
            (Placed::Library(_), _) => {
                return Err(self.broken(node, "a call of a library function is an ordinary call"));
            }
        };
        let fails = self.expressions.alloc(Expr::Call {
            used: called,
            arguments: arguments.into(),
            effects: Effects::none(),
        });
        let holds = self.value(Literal::Unit);
        let choice = self.choice(condition, holds, fails);
        Ok(self.after(steps, choice))
    }

    /// A comparison whose two values are kept in variables, in the order of the code.
    fn kept_comparison(
        &mut self,
        id: ExprId,
        operator: BinaryOperator,
        [left, right]: [ExprId; 2],
    ) -> Result<KeptComparison, ErrorReported> {
        let Operation::Compare(operator) = Operation::from(operator) else {
            return Err(self.broken(self.node(id), "an assertion compares nothing"));
        };
        let ty = self.ty_of(left)?;
        let mut steps = Vec::new();
        let mut values = Vec::new();
        for (side, name) in [(left, "left"), (right, "right")] {
            let value = self.expr(side)?;
            let variable = self.variable(name.to_owned(), ty.clone());
            steps.push(self.keep(variable, value));
            values.push(variable);
        }
        let &[first, second] = &values[..] else {
            return Err(self.broken(self.node(id), "a comparison has two sides"));
        };
        let sides = [first, second].map(|variable| self.variable_value(variable));
        let compared = self.compare(id, Compared { operator, ty }, sides)?;
        Ok(KeptComparison {
            steps,
            condition: self.expressions.alloc(compared),
            values: [first, second],
        })
    }

    fn variable_value(&mut self, variable: VariableId) -> asterion_core::ExprId {
        self.expressions.alloc(Expr::Variable(variable))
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
                if let asterion_resolve::Expr::Literal(literal) = content
                    && self.code.checked.functions.get(&operand).is_some()
                {
                    return self.generic_number(operand, *literal, Sign::Minus);
                }
                let is_written = matches!(content, asterion_resolve::Expr::Literal(_));
                let ty = self.number_type(operand)?;
                let operand = self.expr(operand)?;
                // The smallest number of a type only fits together with its sign (GRM-17).
                if is_written && let Expr::Literal(literal) = &self.expressions[operand] {
                    return Ok(Expr::Literal(expressions::negative(literal.clone())));
                }
                Ok(match ty {
                    Some(ty) => Expr::Negate {
                        ty,
                        operand,
                        place: self.place_of(id),
                    },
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

    /// Where an expression is, for the message of a panic: the path of its file in its package
    /// and its line. The standard library has no place, because its lines say nothing to the
    /// person who wrote the program (MODE-26).
    pub(crate) fn place_of(&self, id: ExprId) -> Option<String> {
        let anchor = Anchor {
            item: self.code.item,
            node: self.node(id),
        };
        let file = self.code.project.file(anchor.item.file);
        if file.package == PackageId::LIBRARY {
            return None;
        }
        file.line(anchor)
    }

    /// The place of a value that `echo` shows, and its code, as in `src/shop.ast:12: total(cart)`
    /// (PRG-77).
    pub(crate) fn place_of_echo(&self, value: ExprId) -> Option<String> {
        let item = self.code.item;
        let node = self.node(value);
        let place = self
            .code
            .project
            .file(item.file)
            .place(Anchor { item, node })?;
        if place.chars().count() <= ECHO {
            return Some(place);
        }
        let start: String = place.chars().take(ECHO).collect();
        Some(format!("{start}..."))
    }

    /// `arguments`, and after them the place of an expression as text, if it has one. A built-in
    /// function that can panic takes it to say where (MODE-26).
    pub(crate) fn with_place(
        &mut self,
        id: ExprId,
        mut arguments: Vec<asterion_core::ExprId>,
    ) -> Box<[asterion_core::ExprId]> {
        if let Some(place) = self.place_of(id) {
            arguments.push(self.value(Literal::String(place)));
        }
        arguments.into()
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
