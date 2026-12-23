//! Calls of functions of numbers and texts that only do what Core does itself: `Add.add` of `i32` is
//! `+`, and a comparison through `Ord.compare` is `<` (TYP-23).

use asterion_span::{ItemId, UnorderedMap};

use crate::built_in::Comparison;
use crate::copies::body;
use crate::pattern::Pattern;
use crate::traits::Implementation;
use crate::tree::{Arm, Body, Expr, ExprId, Function, Literal};
use crate::ty::Ty;

/// The functions of the implementations for numbers, characters, and texts that only do one thing.
#[derive(Default)]
pub(super) struct Simple {
    /// Functions whose code is one expression with their parameters in their order, or a literal.
    direct: UnorderedMap<ItemId, Expr>,
    /// `compare` of `Ord`, with the type that it compares.
    compare: UnorderedMap<ItemId, Ty>,
}

impl Simple {
    /// Finds them. `ord` is the trait `Ord`.
    pub(super) fn new(
        implementations: &[Implementation],
        functions: &[Function],
        ord: Option<ItemId>,
    ) -> Self {
        let mut own = UnorderedMap::default();
        for implementation in implementations {
            if body::is_plain(&implementation.target) {
                for member in &implementation.functions {
                    own.insert(member.used.function, implementation);
                }
            }
        }
        let mut found = Self::default();
        for function in functions {
            let Some(implementation) = own.get(&function.id) else {
                continue;
            };
            let is_whole = function.type_parameters.is_empty();
            if Some(implementation.of) == ord {
                let ty = implementation.target.clone();
                found.compare.insert(function.id, ty);
            } else if is_whole && let Some(expression) = only(&function.body) {
                found.direct.insert(function.id, expression);
            }
        }
        found
    }

    /// Replaces the calls in a body.
    pub(super) fn change(&self, body: &mut Body) {
        let ids: Vec<_> = body.expressions.iter().map(|(id, _)| id).collect();
        for id in &ids {
            if let Some(expression) = self.directly(body, *id) {
                body.expressions[*id] = expression;
            }
        }
        for id in ids {
            if let Some(expression) = self.compared(body, id) {
                body.expressions[id] = expression;
            }
        }
    }

    /// What a call does, without the call.
    fn directly(&self, body: &Body, id: ExprId) -> Option<Expr> {
        let Expr::Call {
            used, arguments, ..
        } = &body.expressions[id]
        else {
            return None;
        };
        let known = self.direct.get(&used.function)?;
        let (first, second) = (arguments.first().copied(), arguments.get(1).copied());
        with_operands(known, first, second)
    }

    /// `match Ord.compare(a, b) { Less => true, _ => false }`, which is how `a < b` is written for a type
    /// that is not known, as `a < b`.
    fn compared(&self, body: &Body, id: ExprId) -> Option<Expr> {
        let Expr::Match { value, arms } = &body.expressions[id] else {
            return None;
        };
        let Expr::Call {
            used, arguments, ..
        } = &body.expressions[*value]
        else {
            return None;
        };
        let ty = self.compare.get(&used.function)?;
        let ([left, right], [found, others]) = (&arguments[..], &arms[..]) else {
            return None;
        };
        let answer = |arm: &Arm| {
            let Expr::Literal(Literal::Bool(answer)) = &body.expressions[arm.value] else {
                return None;
            };
            arm.condition.is_none().then_some(*answer)
        };
        let Pattern::Fields {
            variant: Some(variant),
            ..
        } = &body.patterns[found.pattern]
        else {
            return None;
        };
        if body.patterns[others.pattern] != Pattern::Any {
            return None;
        }
        let operator = match (variant.as_str(), answer(found)?, answer(others)?) {
            ("Less", true, false) => Comparison::Less,
            ("Less", false, true) => Comparison::GreaterOrEqual,
            ("Greater", true, false) => Comparison::Greater,
            ("Greater", false, true) => Comparison::LessOrEqual,
            _ => return None,
        };
        Some(Expr::Compare {
            operator,
            ty: ty.clone(),
            left: *left,
            right: *right,
        })
    }
}

/// The one expression that a body is, if its operands are the parameters in their order.
fn only(body: &Body) -> Option<Expr> {
    let mut value = body.value;
    while let Expr::Block {
        steps,
        value: inner,
    } = &body.expressions[value]
        && steps.is_empty()
    {
        value = *inner;
    }
    let found = &body.expressions[value];
    let operands =
        if let Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } = found {
            vec![*left, *right]
        } else if let Expr::Negate { operand, .. } = found {
            vec![*operand]
        } else if let Expr::Literal(_) = found {
            Vec::new()
        } else {
            return None;
        };
    let is_parameter = |(operand, parameter): (&ExprId, &_)| {
        body.expressions[*operand] == Expr::Variable(*parameter)
    };
    let are_all = operands.len() == body.parameters.len()
        && operands.iter().zip(&body.parameters).all(is_parameter);
    are_all.then(|| body.expressions[value].clone())
}

/// The same expression with other operands.
fn with_operands(known: &Expr, first: Option<ExprId>, second: Option<ExprId>) -> Option<Expr> {
    let mut changed = known.clone();
    if let Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } = &mut changed {
        (*left, *right) = (first?, second?);
    } else if let Expr::Negate { operand, .. } = &mut changed {
        *operand = first?;
    }
    Some(changed)
}
