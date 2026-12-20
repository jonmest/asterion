//! Variables that can change and that clauses of handlers use, or the code of a `handle` that runs
//! on a fiber. The function and the closures of its clauses share such a variable, so it lives in a cell: an object with one field, which they all
//! reach. Its value is read from the field, and `SetField` changes it. Closures that share such a
//! variable (MODE-20) are still refused.

use asterion_core::{Body, Expr, ExprId, VariableId};

use crate::lower::calls;
use crate::lower::effects::clauses;

/// The variables of a body that can change and that a clause uses or changes.
pub(crate) fn shared_variables(body: &Body) -> Vec<VariableId> {
    let mut inside: Vec<ExprId> = Vec::new();
    for (_, expression) in body.expressions.iter() {
        if let Expr::Handle {
            handlers,
            value,
            on_return,
        } = expression
        {
            let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
            inside.extend(clauses.map(|clause| clause.value));
            // The code of such a `handle` runs as a function of its own, on a fiber.
            if clauses::is_later(body, handlers) {
                inside.push(*value);
                inside.extend(on_return.iter().map(|finish| finish.value));
            }
        }
    }
    let mut used = Vec::new();
    for value in inside {
        calls::collect_variables(body, value, &mut used);
    }
    let mut shared: Vec<VariableId> = Vec::new();
    for variable in used {
        if body.variables[variable].is_mutable && !shared.contains(&variable) {
            shared.push(variable);
        }
    }
    shared
}
