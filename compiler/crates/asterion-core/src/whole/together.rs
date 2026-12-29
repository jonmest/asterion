//! Gives several variables new values at once.

use crate::copies;
use crate::in_place::Holds;
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Step, Variable, VariableId};

/// The steps that calculate these values in their order, and give them to the variables. One waits in a variable
/// of its own if the code for a later one needs the old value, or gives the variable another one that this one
/// replaces. Otherwise the change is `all = all.push(x)`, which the step for arrays in place knows. `whole` is the
/// tuple whose parts the variables have, if code can still assign to that.
pub(super) fn changes(
    body: &mut Body,
    values: &[(VariableId, ExprId)],
    whole: Option<VariableId>,
) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut last = Vec::new();
    for (position, (variable, value)) in values.iter().enumerate() {
        let is_same = body.expressions[*value] == Expr::Variable(*variable);
        let assigned: Vec<VariableId> = whole.into_iter().chain([*variable]).collect();
        let mut later = values.iter().skip(position + 1);
        let waits = later.any(|(_, other)| {
            copies::assigns(body, *other, &assigned)
                || (!is_same && copies::reads(body, *other, *variable))
        });
        if !waits {
            if !is_same {
                steps.push(change(body, *variable, *value));
            }
            continue;
        }
        let next = body.variables.alloc(Variable {
            // A debugger does not show it, because no person wrote it.
            name: "_next".to_owned(),
            is_mutable: false,
            holds: Holds::Value,
            ..body.variables[*variable].clone()
        });
        steps.push(step(body, next, *value));
        let value = body.expressions.alloc(Expr::Variable(next));
        last.push(change(body, *variable, value));
    }
    steps.extend(last);
    steps
}

/// `variable = value`. It has no place of its own, so a debugger stops only at the value.
fn change(body: &mut Body, variable: VariableId, value: ExprId) -> Step {
    Step {
        pattern: body.patterns.alloc(Pattern::Any),
        value: body.expressions.alloc(Expr::Assign { variable, value }),
    }
}

/// `let variable = value`
pub(super) fn step(body: &mut Body, variable: VariableId, value: ExprId) -> Step {
    Step {
        pattern: body.patterns.alloc(Pattern::Variable(variable, None)),
        value,
    }
}
