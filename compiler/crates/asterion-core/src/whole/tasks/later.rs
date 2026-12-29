//! Clauses of handlers that do something after `resume` (EFF-12).

use crate::in_place;
use crate::tree::{Body, Clause, Expr, ExprId, Handler};

/// Where an expression is in a clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    /// Its value is the value of the clause.
    Last,
    /// Something happens after it.
    Inside,
}

/// Whether a clause of these handlers calls `resume` and then does something more.
#[must_use]
pub fn goes_on_after_resume(body: &Body, handlers: &[Handler]) -> bool {
    let mut clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
    clauses.any(|clause| clause.goes_on_after_resume(body))
}

impl Clause {
    /// Whether it calls `resume` and then does something more. `body` is the code that it is in.
    #[must_use]
    pub fn goes_on_after_resume(&self, body: &Body) -> bool {
        resumes_later(body, self.value, Position::Last)
    }
}

/// Whether a clause calls `resume` and then does something more.
fn resumes_later(body: &Body, id: ExprId, position: Position) -> bool {
    let expression = &body.expressions[id];
    let later = |inside: ExprId, position: Position| resumes_later(body, inside, position);
    if let Expr::Resume(answer) = expression {
        return position == Position::Inside || later(*answer, Position::Inside);
    }
    if let Expr::Block { steps, value } = expression {
        let deferred = steps
            .iter()
            .any(|step| matches!(body.expressions[step.value], Expr::Defer { .. }));
        let last = if deferred { Position::Inside } else { position };
        return steps.iter().any(|step| later(step.value, Position::Inside)) || later(*value, last);
    }
    if let Expr::Match { value, arms } = expression {
        let mut inside = arms.iter().filter_map(|arm| arm.condition).chain([*value]);
        return inside.any(|inside| later(inside, Position::Inside))
            || arms.iter().any(|arm| later(arm.value, position));
    }
    // A closure cannot `resume`, and the clauses of another `handle` resume their own code.
    if let Expr::Closure { .. } = expression {
        return false;
    }
    if let Expr::Handle {
        value, on_return, ..
    } = expression
    {
        let mut inside = on_return.iter().map(|finish| finish.value).chain([*value]);
        return inside.any(|inside| later(inside, Position::Inside));
    }
    let mut inside = in_place::children(expression)
        .into_iter()
        .map(|link| link.expr);
    inside.any(|inside| later(inside, Position::Inside))
}
