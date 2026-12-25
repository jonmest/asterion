//! The code of a function, for what its type parameters stand for in a copy of it.

use asterion_span::UnorderedSet;

use crate::copies::within::Within;
use crate::in_place::{self, Reach};
use crate::traits::Used;
use crate::tree::{Body, Clause, Effects, Expr, ExprId, Handler, Literal, LoopId, VariableId};
use crate::ty::{Associated, Fixed, Ty};

impl Within<'_> {
    /// The same code in the other place. `None` if Core cannot say one of its types there.
    pub(super) fn body(&self, body: &Body) -> Option<Body> {
        let mut found = body.clone();
        found.effects = self.ty(&body.effects)?;
        for (id, variable) in body.variables.iter() {
            found.variables[id].ty = self.ty(&variable.ty)?;
        }
        for (id, _) in body.expressions.iter() {
            self.expression(&mut found.expressions[id])?;
        }
        Some(found)
    }

    /// Changes the types and the evidence of an expression, and not what is inside of it.
    fn expression(&self, expression: &mut Expr) -> Option<()> {
        match expression {
            Expr::Call { used, effects, .. } => {
                *used = self.used(used)?;
                self.effects(effects)?;
            }
            Expr::Function(used) => *used = self.used(used)?,
            Expr::Apply { effects, .. } | Expr::BuiltIn { effects, .. } => self.effects(effects)?,
            Expr::Perform {
                types,
                evidence,
                effects,
                ..
            } => {
                *types = self.types(types)?;
                *evidence = self.all_evidence(evidence)?;
                self.effects(effects)?;
            }
            Expr::Closure { effects: ty, .. }
            | Expr::Create { ty, .. }
            | Expr::Array { ty, .. }
            | Expr::List { ty, .. }
            | Expr::Wrap { ty, .. }
            | Expr::Compare { ty, .. }
            | Expr::Text { ty, .. } => *ty = self.ty(ty)?,
            Expr::Handle {
                handlers, result, ..
            } => {
                *result = self.ty(result)?;
                for handler in handlers {
                    self.handler(handler)?;
                }
            }
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Block { .. }
            | Expr::Match { .. }
            | Expr::Value(_)
            | Expr::Tuple(_)
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Not(_)
            | Expr::Join(_)
            | Expr::Resume(_)
            | Expr::Defer { .. }
            | Expr::Try { .. }
            | Expr::Assign { .. }
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Return(_)
            | Expr::Panic(_) => {}
        }
        Some(())
    }

    fn effects(&self, effects: &mut Effects) -> Option<()> {
        effects.row = self.ty(&effects.row)?;
        Some(())
    }

    fn handler(&self, handler: &mut Handler) -> Option<()> {
        for clause in &mut handler.clauses {
            let Clause {
                evidence, fixed, ..
            } = clause;
            for position in evidence.iter_mut() {
                *position = self.moved(*position)?;
            }
            *fixed = self.fixed(fixed)?.into();
        }
        Some(())
    }

    /// The types that bounds fix, without those of type parameters that are known in the copy.
    pub(super) fn fixed(&self, all: &[Fixed]) -> Option<Vec<Fixed>> {
        let left = all
            .iter()
            .filter(|fixed| !self.names.contains(&fixed.of.of));
        let fixed = left.map(|fixed| {
            Some(Fixed {
                of: Associated { ..fixed.of.clone() },
                ty: self.ty(&fixed.ty)?,
            })
        });
        fixed.collect()
    }
}

/// What an expression that uses a function should be instead.
pub(super) enum Change {
    /// The same with another function.
    Used { id: ExprId, used: Used },
    /// A number.
    Literal { id: ExprId, literal: Literal },
}

/// Changes the functions that a body uses.
pub(super) fn apply(body: &mut Body, changes: Vec<Change>) {
    for change in changes {
        match change {
            Change::Used { id, used: other } => {
                if let Expr::Call { used, .. } | Expr::Function(used) = &mut body.expressions[id] {
                    *used = other;
                }
            }
            Change::Literal { id, literal } => body.expressions[id] = Expr::Literal(literal),
        }
    }
}

/// All expressions that the code of a body consists of.
pub(crate) fn all_code(body: &Body) -> Vec<ExprId> {
    code_from(body, body.value, usize::MAX).unwrap_or_default()
}

/// The expressions that the code at `start` consists of. `None` if there are more than `most`.
pub(super) fn code_from(body: &Body, start: ExprId, most: usize) -> Option<Vec<ExprId>> {
    let mut found = UnorderedSet::default();
    let mut all = Vec::new();
    let mut left = vec![start];
    while let Some(id) = left.pop() {
        if !found.insert(id) {
            continue;
        }
        all.push(id);
        if all.len() > most {
            return None;
        }
        let children = in_place::children(&body.expressions[id]).into_iter();
        left.extend(children.map(|link| link.expr));
    }
    Some(all)
}

/// Whether code that runs later, such as that of a closure, has the parameter of a function as well. That code
/// keeps the state of its time, so the parameter has to be a variable of its own.
pub(crate) fn has_later(body: &Body, value: ExprId, parameter: VariableId) -> bool {
    let is_it = |id: &ExprId| body.expressions[*id] == Expr::Variable(parameter);
    let all = code_from(body, value, usize::MAX).unwrap_or_default();
    let here = code_here(body, value);
    all.iter().filter(|id| is_it(id)).count() != here.iter().filter(|id| is_it(id)).count()
}

/// The code that runs where it is written, and not that of closures, clauses, and `defer`.
pub(crate) fn code_here(body: &Body, start: ExprId) -> Vec<ExprId> {
    let mut seen = UnorderedSet::default();
    let mut all = Vec::new();
    let mut left = vec![start];
    while let Some(id) = left.pop() {
        if seen.insert(id) {
            all.push(id);
            let children = in_place::children(&body.expressions[id]).into_iter();
            let here = children.filter(|link| link.reach == Reach::Here);
            left.extend(here.map(|link| link.expr));
        }
    }
    all
}

/// Whether some code reads a variable, or can go on somewhere else in the function that may read it. What waits
/// for that code must not have changed the variable yet.
pub(crate) fn reads(body: &Body, code: ExprId, variable: VariableId) -> bool {
    let all = code_from(body, code, usize::MAX).unwrap_or_default();
    let mut expressions = all.iter().map(|id| &body.expressions[*id]);
    let is_inside = |wanted: LoopId| {
        let mut expressions = all.iter().map(|id| &body.expressions[*id]);
        expressions.any(|expression| matches!(expression, Expr::Loop { id, .. } if *id == wanted))
    };
    expressions.any(|expression| {
        if let Expr::Break(around) | Expr::Continue(around) = expression {
            return !is_inside(*around);
        }
        *expression == Expr::Variable(variable)
    })
}

/// Whether some code gives one of these variables a new value.
pub(crate) fn assigns(body: &Body, code: ExprId, variables: &[VariableId]) -> bool {
    let all = code_from(body, code, usize::MAX).unwrap_or_default();
    all.iter().any(|id| {
        let expression = &body.expressions[*id];
        matches!(expression, Expr::Assign { variable, .. } if variables.contains(variable))
    })
}

/// Takes out what nothing in the body refers to any more. The targets look at all expressions, so what
/// is left there would count: a closure that is gone would still share the variables that it uses.
pub(crate) fn without_unused(body: &mut Body) {
    let mut used = UnorderedSet::default();
    for id in code_from(body, body.value, usize::MAX).unwrap_or_default() {
        used.insert(id);
    }
    let ids: Vec<_> = body.expressions.iter().map(|(id, _)| id).collect();
    for id in ids {
        if !used.contains(&id) {
            body.expressions[id] = Expr::Literal(Literal::Unit);
        }
    }
}

/// Whether a type is one of those that Core compares and calculates with itself.
pub(super) fn is_plain(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::String | Ty::Unit
    )
}
