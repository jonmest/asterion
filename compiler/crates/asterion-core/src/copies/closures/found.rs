//! What a body says about its closures and its variables.

use asterion_span::{UnorderedMap, UnorderedSet};

use crate::copies::closures::callee;
use crate::in_place;
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, VariableId};

/// The variables that always are the same closure, or the same function.
pub(super) fn closures_in(body: &Body) -> UnorderedMap<VariableId, ExprId> {
    let mut found = UnorderedMap::default();
    for (_, expression) in body.expressions.iter() {
        let Expr::Block { steps, .. } = expression else {
            continue;
        };
        for step in steps {
            if let Pattern::Variable(variable, None) = body.patterns[step.pattern]
                && !body.variables[variable].is_mutable
                && let Expr::Closure { .. } | Expr::Function(_) = body.expressions[step.value]
            {
                found.insert(variable, step.value);
            }
        }
    }
    found
}

/// The variables that a closure declares.
pub(super) fn own_variables(body: &Body, closure: ExprId) -> UnorderedSet<VariableId> {
    let mut own = UnorderedSet::default();
    let code = callee::code_from(body, closure, usize::MAX).unwrap_or_default();
    for id in code {
        for variable in in_place::declared_by(body, id) {
            own.insert(variable);
        }
    }
    own
}

/// The code of a function that is directly in it, and not that of closures. The clause of a handler is
/// a part of it: what catches a failure around the `handle` also catches that of the clause.
pub(super) fn code_here(body: &Body, start: ExprId) -> Vec<ExprId> {
    let mut found = UnorderedSet::default();
    let mut all = Vec::new();
    let mut left = vec![start];
    while let Some(id) = left.pop() {
        if !found.insert(id) {
            continue;
        }
        all.push(id);
        if let Expr::Closure { .. } = body.expressions[id] {
            continue;
        }
        let children = in_place::children(&body.expressions[id]).into_iter();
        left.extend(children.map(|link| link.expr));
    }
    all
}

/// The variable that an argument is, if nothing ever changes it.
pub(super) fn unchanged(body: &Body, argument: ExprId) -> Option<VariableId> {
    let Expr::Variable(variable) = body.expressions[argument] else {
        return None;
    };
    (!body.variables[variable].is_mutable).then_some(variable)
}
