//! Finds the calls that end a function by calling it again (EXP-30).

use asterion_span::ItemId;

use crate::in_place;
use crate::tree::{Body, Expr, ExprId};

/// Where an expression is in the code of a function.
#[derive(Clone, Copy)]
enum Position {
    /// Its value is the result of the function, and nothing runs after it.
    Last,
    /// Something can still run after it, but a `return` inside of it ends the function.
    Before,
}

impl Body {
    /// The calls of `function`, whose code this is, after which nothing else of it runs, so that a
    /// target can go back to the start of the code instead of calling it. A call is not one of them
    /// in a closure, in the code or a clause of a `handle`, in a call whose failure is caught, or
    /// where deferred code still has to run (EXP-38), nor through a trait, where it could reach
    /// another implementation. With the same types, such a call gives itself the same evidence and
    /// handlers.
    #[must_use]
    pub fn tail_calls(&self, function: ItemId) -> Vec<ExprId> {
        let mut found = Vec::new();
        let mut left = vec![(self.value, Position::Last)];
        while let Some((id, position)) = left.pop() {
            let expression = &self.expressions[id];
            let children = in_place::children(expression);
            let mut inside: Vec<_> = children.iter().map(|link| link.expr).collect();
            if let Expr::Closure { .. }
            | Expr::Handle { .. }
            | Expr::Try { .. }
            | Expr::Defer { .. } = expression
            {
                continue;
            }
            if let Expr::Return(value) = expression {
                left.push((*value, Position::Last));
                continue;
            }
            if let Expr::Block { steps, value } = expression {
                let is_defer = |id: ExprId| matches!(self.expressions[id], Expr::Defer { .. });
                let before = steps.iter().map(|step| step.value);
                inside = before.take_while(|step| !is_defer(*step)).collect();
                if inside.len() == steps.len() {
                    left.push((*value, position));
                }
            } else if let Expr::Match { arms, .. } = expression {
                inside.retain(|id| !arms.iter().any(|arm| arm.value == *id));
                left.extend(arms.iter().map(|arm| (arm.value, position)));
            } else if let (Expr::Call { used, .. }, Position::Last) = (expression, position)
                && used.function == function
                && used.member.is_none()
            {
                found.push(id);
            }
            left.extend(inside.into_iter().map(|id| (id, Position::Before)));
        }
        found
    }
}
