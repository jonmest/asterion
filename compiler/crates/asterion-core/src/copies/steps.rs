//! Calls of functions of numbers that are one built-in step for their type, such as `to_i64` of an
//! `i32` or `sqrt`: the step comes to the place of the call (TYP-84).

use asterion_span::{ItemId, UnorderedMap};

use crate::built_in::{BuiltIn, WholeOperation};
use crate::tree::{Body, Effects, Expr, ExprId, Function, Literal};

/// How often steps are looked for: one can call another one, which calls a built-in function.
const ROUNDS: usize = 3;

/// What a function does.
#[derive(Clone)]
struct Step {
    /// `None` if it gives back its operand.
    function: Option<BuiltIn>,
    operands: Vec<Operand>,
}

#[derive(Clone)]
enum Operand {
    /// The parameter at this position.
    Parameter(usize),
    Literal(Literal),
}

/// The functions that are one step.
#[derive(Default)]
pub(super) struct Steps {
    found: UnorderedMap<ItemId, Step>,
}

impl Steps {
    /// Finds them among the copies for types.
    pub(super) fn of(made: &[Function]) -> Self {
        let mut steps = Self::default();
        for _ in 0..ROUNDS {
            for function in made {
                let is_whole = function.type_parameters.is_empty();
                if is_whole && let Some(step) = steps.step(&function.body) {
                    steps.found.insert(function.id, step);
                }
            }
        }
        steps
    }

    /// The step that a body is.
    fn step(&self, body: &Body) -> Option<Step> {
        let value = without_blocks(body, body.value);
        let operand = |id: &ExprId| {
            if let Expr::Literal(literal) = &body.expressions[*id] {
                return Some(Operand::Literal(literal.clone()));
            }
            let Expr::Variable(variable) = &body.expressions[*id] else {
                return None;
            };
            let mut parameters = body.parameters.iter();
            let position = parameters.position(|parameter| parameter == variable)?;
            Some(Operand::Parameter(position))
        };
        let found = &body.expressions[value];
        if let Expr::Variable(_) = found {
            return Some(Step {
                function: None,
                operands: vec![operand(&value)?],
            });
        }
        if let Expr::BuiltIn {
            function,
            arguments,
            ..
        } = found
            && is_of_numbers(*function)
        {
            return Some(Step {
                function: Some(*function),
                operands: arguments.iter().map(operand).collect::<Option<_>>()?,
            });
        }
        let Expr::Call {
            used, arguments, ..
        } = found
        else {
            return None;
        };
        let step = self.found.get(&used.function)?.clone();
        let arguments: Vec<_> = arguments.iter().map(operand).collect::<Option<_>>()?;
        let operands = step.operands.into_iter().map(|operand| match operand {
            Operand::Parameter(position) => arguments.get(position).cloned(),
            Operand::Literal(_) => Some(operand),
        });
        Some(Step {
            operands: operands.collect::<Option<_>>()?,
            ..step
        })
    }

    /// Replaces the calls in a body.
    pub(super) fn change(&self, body: &mut Body) {
        let ids: Vec<_> = body.expressions.iter().map(|(id, _)| id).collect();
        for id in ids {
            if let Some(expression) = self.directly(body, id) {
                body.expressions[id] = expression;
            }
        }
    }

    /// What a call does, without the call.
    fn directly(&self, body: &mut Body, id: ExprId) -> Option<Expr> {
        let Expr::Call {
            used, arguments, ..
        } = &body.expressions[id]
        else {
            return None;
        };
        let step = self.found.get(&used.function)?;
        let arguments = arguments.clone();
        // Code runs as often as before, and in the same order.
        let is_fixed = |position: usize| {
            arguments
                .get(position)
                .is_some_and(|argument| is_fixed(body, *argument))
        };
        let run = (0..arguments.len()).filter(|position| !is_fixed(*position));
        let used = step.operands.iter().filter_map(|operand| match operand {
            Operand::Parameter(position) if !is_fixed(*position) => Some(*position),
            Operand::Parameter(_) | Operand::Literal(_) => None,
        });
        if !used.eq(run) {
            return None;
        }
        let operands = step.operands.iter().map(|operand| match operand {
            Operand::Parameter(position) => arguments.get(*position).copied(),
            Operand::Literal(literal) => {
                Some(body.expressions.alloc(Expr::Literal(literal.clone())))
            }
        });
        let operands: Box<[ExprId]> = operands.collect::<Option<_>>()?;
        Some(match &step.function {
            Some(function) => Expr::BuiltIn {
                function: *function,
                arguments: operands,
                effects: Effects::none(),
            },
            None => body.expressions[*operands.first()?].clone(),
        })
    }
}

/// Whether an expression has the same value wherever it is, and does nothing.
fn is_fixed(body: &Body, id: ExprId) -> bool {
    if let Expr::Variable(variable) = body.expressions[id] {
        return !body.variables[variable].is_mutable;
    }
    matches!(body.expressions[id], Expr::Literal(_))
}

/// Whether a built-in function only calculates with numbers.
fn is_of_numbers(function: BuiltIn) -> bool {
    matches!(
        function,
        BuiltIn::Convert(..)
            | BuiltIn::Narrow(..)
            | BuiltIn::Whole(
                WholeOperation::Wrapping(..)
                    | WholeOperation::Checked(..)
                    | WholeOperation::Saturating(..),
                _,
            )
            | BuiltIn::Bits(..)
            | BuiltIn::Count(..)
            | BuiltIn::Float(..)
    )
}

/// The value of blocks that do nothing else.
pub(super) fn without_blocks(body: &Body, mut value: ExprId) -> ExprId {
    while let Expr::Block {
        steps,
        value: inner,
    } = &body.expressions[value]
        && steps.is_empty()
    {
        value = *inner;
    }
    value
}
