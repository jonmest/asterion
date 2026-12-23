//! The expressions directly inside of one, to be replaced by others.

use crate::tree::{Expr, ExprId, Handler, Return};

/// All of them.
pub(crate) fn children_mut(expr: &mut Expr) -> Vec<&mut ExprId> {
    match expr {
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Break(_)
        | Expr::Continue(_) => Vec::new(),
        Expr::Block { steps, value } => {
            let steps = steps.iter_mut().map(|step| &mut step.value);
            steps.chain([value]).collect()
        }
        Expr::Match { value, arms } => {
            let arms = arms
                .iter_mut()
                .flat_map(|arm| arm.condition.iter_mut().chain([&mut arm.value]));
            [value].into_iter().chain(arms).collect()
        }
        Expr::Call { arguments, .. }
        | Expr::BuiltIn { arguments, .. }
        | Expr::Perform { arguments, .. }
        | Expr::Tuple(arguments)
        | Expr::Array {
            elements: arguments,
            ..
        }
        | Expr::Join(arguments) => arguments.iter_mut().collect(),
        Expr::Apply {
            function,
            arguments,
            ..
        } => [function].into_iter().chain(arguments).collect(),
        Expr::Create { fields, .. } => fields.iter_mut().map(|field| &mut field.value).collect(),
        Expr::List { elements, rest, .. } => elements.iter_mut().chain(rest).collect(),
        Expr::Wrap { value, .. }
        | Expr::Element { value, .. }
        | Expr::Field { value, .. }
        | Expr::Negate { operand: value, .. }
        | Expr::Not(value)
        | Expr::Text { value, .. }
        | Expr::Resume(value)
        | Expr::Try { value, .. }
        | Expr::Assign { value, .. }
        | Expr::Loop { body: value, .. }
        | Expr::Return(value)
        | Expr::Panic(value)
        | Expr::Closure { value, .. }
        | Expr::Defer { value, .. } => vec![value],
        Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } => {
            vec![left, right]
        }
        Expr::Handle {
            handlers,
            value,
            on_return,
            ..
        } => in_handle(handlers, value, on_return.as_mut()),
    }
}

fn in_handle<'expr>(
    handlers: &'expr mut [Handler],
    value: &'expr mut ExprId,
    on_return: Option<&'expr mut Return>,
) -> Vec<&'expr mut ExprId> {
    let clauses = handlers
        .iter_mut()
        .flat_map(|handler| handler.clauses.iter_mut())
        .map(|clause| &mut clause.value);
    let finish = on_return.map(|finish| &mut finish.value);
    [value].into_iter().chain(clauses).chain(finish).collect()
}
