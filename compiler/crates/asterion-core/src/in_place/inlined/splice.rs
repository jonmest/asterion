//! Puts code of a function into another body, and steps before the expressions that need them.

use asterion_span::{UnorderedMap, UnorderedSet};

use crate::copies;
use crate::in_place::tree;
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, PatternId, Step, VariableId};
use crate::ty::Ty;

/// Puts steps before the expressions that they are for: into the block that has the expression as a step,
/// or into a new one around it.
pub(super) fn put_before(body: &mut Body, new: &UnorderedMap<ExprId, Vec<Step>>) {
    for id in runs_with(body, new) {
        let children = tree::children(&body.expressions[id]);
        if !children.iter().any(|child| new.get(&child.expr).is_some()) {
            continue;
        }
        let mut expr = body.expressions[id].clone();
        if let Expr::Block { steps, value } = &mut expr {
            *steps = with_steps_before(steps, *value, new);
        } else {
            for child in copies::children_mut(&mut expr) {
                *child = around(body, new, *child);
            }
        }
        body.expressions[id] = expr;
    }
    body.value = around(body, new, body.value);
}

/// The expressions that run when these steps are in the body. A step can have another expression inside
/// of it that gets some.
fn runs_with(body: &Body, new: &UnorderedMap<ExprId, Vec<Step>>) -> Vec<ExprId> {
    let mut seen = UnorderedSet::default();
    let mut found = Vec::new();
    let mut left = vec![body.value];
    while let Some(id) = left.pop() {
        if seen.insert(id) {
            found.push(id);
            let children = tree::children(&body.expressions[id]);
            left.extend(children.iter().map(|child| child.expr));
            left.extend(new.get(&id).into_iter().flatten().map(|step| step.value));
        }
    }
    found
}

/// The steps of a block, with the new ones before each that has some, and before its value.
fn with_steps_before(
    steps: &[Step],
    value: ExprId,
    new: &UnorderedMap<ExprId, Vec<Step>>,
) -> Box<[Step]> {
    let mut longer = Vec::new();
    for step in steps {
        longer.extend(new.get(&step.value).into_iter().flatten());
        longer.push(*step);
    }
    longer.extend(new.get(&value).into_iter().flatten());
    longer.into()
}

/// A block with the steps for an expression around it, or the expression itself if it has none.
fn around(body: &mut Body, new: &UnorderedMap<ExprId, Vec<Step>>, expr: ExprId) -> ExprId {
    let Some(steps) = new.get(&expr) else {
        return expr;
    };
    body.expressions.alloc(Expr::Block {
        steps: steps.as_slice().into(),
        value: expr,
    })
}

/// Copies code into a body.
pub(super) struct Splice<'code> {
    pub(super) code: &'code Body,
    pub(super) body: &'code mut Body,
    /// The variables of the code in the body.
    pub(super) variables: UnorderedMap<VariableId, VariableId>,
    /// The parameter that is changed.
    pub(super) changed: VariableId,
    /// What it is in the body: a variable, or a field of one.
    pub(super) receiver: ExprId,
    /// Who handles the effects of the call. The code of the function finds them as what its caller
    /// provides, and in the body they have to be named.
    pub(super) handlers: Box<[VariableId]>,
}

impl Splice<'_> {
    pub(super) fn variable(&mut self, variable: VariableId) -> VariableId {
        if let Some(known) = self.variables.get(&variable) {
            return *known;
        }
        let new = self
            .body
            .variables
            .alloc(self.code.variables[variable].clone());
        self.variables.insert(variable, new);
        new
    }

    pub(super) fn step(&mut self, step: Step) -> Step {
        Step {
            value: self.expression(step.value),
            pattern: self.pattern(step.pattern),
        }
    }

    pub(super) fn expression(&mut self, id: ExprId) -> ExprId {
        let mut expr = self.code.expressions[id].clone();
        if expr == Expr::Variable(self.changed) {
            return self.read(self.receiver);
        }
        for child in copies::children_mut(&mut expr) {
            *child = self.expression(*child);
        }
        if let Expr::Variable(variable) | Expr::Assign { variable, .. } = &mut expr {
            *variable = self.variable(*variable);
        }
        if let Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. } = &mut expr
            && effects.row != Ty::pure()
        {
            let own = effects.handlers.iter();
            effects.handlers = own.chain(&self.handlers).copied().collect();
        }
        if let Expr::Block { steps, .. } = &mut expr {
            for step in steps {
                step.pattern = self.pattern(step.pattern);
            }
        }
        if let Expr::Match { arms, .. } = &mut expr {
            for arm in arms {
                arm.pattern = self.pattern(arm.pattern);
            }
        }
        self.body.expressions.alloc(expr)
    }

    /// Another read of the same variable or field, because each has a place of its own.
    fn read(&mut self, id: ExprId) -> ExprId {
        let mut expr = self.body.expressions[id].clone();
        if let Expr::Field { value, .. } = &mut expr {
            *value = self.read(*value);
        }
        self.body.expressions.alloc(expr)
    }

    fn pattern(&mut self, id: PatternId) -> PatternId {
        let mut pattern = self.code.patterns[id].clone();
        match &mut pattern {
            Pattern::Any | Pattern::Literal(_) => {}
            Pattern::Variable(variable, inner) => {
                *variable = self.variable(*variable);
                if let Some(inner) = inner {
                    *inner = self.pattern(*inner);
                }
            }
            Pattern::Tuple(parts) | Pattern::Or(parts) => {
                for part in parts {
                    *part = self.pattern(*part);
                }
            }
            Pattern::Array { elements, rest, .. } => {
                for part in elements.iter_mut().chain(rest) {
                    *part = self.pattern(*part);
                }
            }
            Pattern::Fields { fields, .. } => {
                for field in fields {
                    field.pattern = self.pattern(field.pattern);
                }
            }
            Pattern::Wrapped(inner) => *inner = self.pattern(*inner),
        }
        self.body.patterns.alloc(pattern)
    }
}
