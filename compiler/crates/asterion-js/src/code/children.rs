//! The expressions directly inside an expression, and whether one uses a variable.

use asterion_core::{Body, Expr, ExprId, Handler, Return, VariableId};

/// The expressions directly inside an expression.
fn children(expression: &Expr) -> Vec<ExprId> {
    let mut all = Vec::new();
    match expression {
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Break(_)
        | Expr::Continue(_) => {}
        Expr::Block { steps, value } => {
            all.extend(steps.iter().map(|step| step.value));
            all.push(*value);
        }
        Expr::Match { value, arms } => {
            all.push(*value);
            all.extend(
                arms.iter()
                    .flat_map(|arm| arm.condition.into_iter().chain([arm.value])),
            );
        }
        Expr::Call { arguments, .. }
        | Expr::BuiltIn { arguments, .. }
        | Expr::Perform { arguments, .. } => all.extend(arguments.iter().copied()),
        Expr::Apply {
            function,
            arguments,
            ..
        } => all.extend([*function].into_iter().chain(arguments.iter().copied())),
        Expr::Closure { value, .. }
        | Expr::Wrap { value, .. }
        | Expr::Element { value, .. }
        | Expr::Field { value, .. }
        | Expr::Text { value, .. }
        | Expr::Resume(value)
        | Expr::Defer { value, .. }
        | Expr::Try { value, .. }
        | Expr::Assign { value, .. }
        | Expr::Return(value)
        | Expr::Panic(value)
        | Expr::Not(value) => all.push(*value),
        Expr::Loop { body, .. } => all.push(*body),
        Expr::Negate { operand, .. } => all.push(*operand),
        Expr::Tuple(parts) | Expr::Join(parts) => all.extend(parts.iter().copied()),
        Expr::Array { elements, .. } => all.extend(elements.iter().copied()),
        Expr::List { elements, rest, .. } => {
            all.extend(elements.iter().copied());
            all.extend(*rest);
        }
        Expr::Create { fields, .. } => all.extend(fields.iter().map(|field| field.value)),
        Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } => {
            all.push(*left);
            all.push(*right);
        }
        Expr::Handle {
            handlers,
            value,
            on_return,
            ..
        } => handled(handlers, *value, on_return.as_ref(), &mut all),
    }
    all
}

/// Adds the code of a `Handle`, its clauses, and its `return` clause to `all`.
fn handled(handlers: &[Handler], value: ExprId, on_return: Option<&Return>, all: &mut Vec<ExprId>) {
    all.push(value);
    let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
    all.extend(clauses.map(|clause| clause.value));
    all.extend(on_return.map(|on_return| on_return.value));
}

/// Whether `expr` reads or changes any of `variables`, including inside closures and clauses.
pub(crate) fn mentions(body: &Body, expr: ExprId, variables: &[VariableId]) -> bool {
    let mut pending = vec![expr];
    while let Some(id) = pending.pop() {
        let expression = &body.expressions[id];
        if let Expr::Variable(variable) = expression {
            if variables.contains(variable) {
                return true;
            }
        } else if let Expr::Assign { variable, value } = expression {
            if variables.contains(variable) {
                return true;
            }
            pending.push(*value);
        } else {
            pending.extend(children(expression));
        }
    }
    false
}
