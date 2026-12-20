//! Variables that can change and that clauses of handlers or closures use from outside, or the
//! code of a `handle` that runs on a fiber. The function and those clauses, closures, and fibers
//! share such a variable, so it lives in a cell: an object with one field, which they all reach
//! (MODE-20). Its value is read from the field, and
//! `SetField` changes it, which lets go of the old value. A closure captures the cell itself, so
//! it sees every change, and the cell lives as long as the last one that holds it.

use asterion_core::{Body, Expr, ExprId, VariableId};

use crate::lower::code::{children, closures};
use crate::lower::control::matches;
use crate::lower::effects::handle::clauses;

/// The variables of a body that can change and that a clause, a closure, or the code of a `handle`
/// on a fiber uses or changes from outside of its own code.
pub(crate) fn shared_variables(body: &Body) -> Vec<VariableId> {
    let mut shared: Vec<VariableId> = Vec::new();
    for (_, expression) in body.expressions.iter() {
        if let Expr::Handle {
            handlers,
            value,
            on_return,
        } = expression
        {
            let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
            for clause in clauses {
                add_shared(body, clause.value, &clause.parameters, &mut shared);
            }
            // The code of such a `handle` runs as a function of its own, on a fiber.
            if clauses::is_later(body, handlers) {
                add_shared(body, *value, &[], &mut shared);
                if let Some(finish) = on_return {
                    add_shared(body, finish.value, &[finish.parameter], &mut shared);
                }
            }
        } else if let Expr::Closure {
            parameters, value, ..
        } = expression
        {
            add_shared(body, *value, parameters, &mut shared);
        }
    }
    shared
}

/// Adds the variables that can change and that the code `value` uses but does not declare.
fn add_shared(body: &Body, value: ExprId, parameters: &[VariableId], shared: &mut Vec<VariableId>) {
    let mut used = Vec::new();
    closures::collect_variables(body, value, &mut used);
    let mut inside = parameters.to_vec();
    declared_in(body, value, &mut inside);
    for variable in used {
        let is_outside = !inside.contains(&variable);
        if body.variables[variable].is_mutable && is_outside && !shared.contains(&variable) {
            shared.push(variable);
        }
    }
}

/// Adds the variables that the code of an expression declares: in patterns, and as parameters of
/// the closures and clauses in it.
fn declared_in(body: &Body, id: ExprId, found: &mut Vec<VariableId>) {
    let mut left = vec![id];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        if let Expr::Block { steps, .. } = expression {
            for step in steps {
                matches::pattern_variables(body, step.pattern, found);
            }
        } else if let Expr::Match { arms, .. } = expression {
            for arm in arms {
                matches::pattern_variables(body, arm.pattern, found);
            }
        } else if let Expr::Closure { parameters, .. } = expression {
            found.extend(parameters.iter().copied());
        } else if let Expr::Handle {
            handlers,
            on_return,
            ..
        } = expression
        {
            let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
            for clause in clauses {
                found.extend(clause.parameters.iter().copied());
            }
            found.extend(on_return.iter().map(|ending| ending.parameter));
        }
        left.extend(children::children(expression));
    }
}
