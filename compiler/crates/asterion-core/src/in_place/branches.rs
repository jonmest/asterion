//! Gives a variable its new value in each branch that makes one (EXP-07).
//!
//! `items = if c { items.push(x) } else { items }` means `if c { items = items.push(x) }`, and the rest of
//! this pass only knows the second form.

use crate::in_place::tree::{self, Tree};
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Field, Literal, Step, VariableId};

/// Moves an assignment to the ends of the branches and blocks that make its value, if `is_change` says
/// that one of them is a change of the variable.
pub(crate) fn into_branches(
    body: &mut Body,
    is_change: impl Fn(&Body, VariableId, ExprId) -> bool,
) {
    let has_ends = |body: &Body, assign: &Expr| {
        matches!(assign, Expr::Assign { value, .. }
            if matches!(body.expressions[*value], Expr::Match { .. }) || block(body, *value).is_some())
    };
    if !body
        .expressions
        .iter()
        .any(|(_, expr)| has_ends(body, expr))
    {
        return;
    }
    let tree = Tree::of(body);
    for assign in tree.all() {
        let Expr::Assign { variable, value } = body.expressions[*assign] else {
            continue;
        };
        if !has_ends(body, &body.expressions[*assign]) || tree.is_repeated(*assign) {
            continue;
        }
        let ends = ends(body, &tree, value).unwrap_or_default();
        if ends.iter().any(|end| is_change(body, variable, *end)) {
            let moved = moved(body, variable, value);
            body.expressions[*assign] = body.expressions[moved].clone();
        }
    }
}

/// The expressions of which one is the value. `None` if code runs after one of them, or if one has more
/// than one place.
fn ends(body: &Body, tree: &Tree, value: ExprId) -> Option<Vec<ExprId>> {
    let mut found = Vec::new();
    let mut left = vec![value];
    while let Some(id) = left.pop() {
        if tree.is_repeated(id) {
            return None;
        }
        if let Expr::Match { arms, .. } = &body.expressions[id] {
            left.extend(arms.iter().map(|arm| arm.value));
        } else if let Some((steps, value)) = block(body, id) {
            let mut steps = steps.iter().map(|step| &body.expressions[step.value]);
            if steps.any(|step| matches!(step, Expr::Defer { .. })) {
                return None;
            }
            left.push(value);
        } else {
            found.push(id);
        }
    }
    Some(found)
}

/// The steps of a block and its value. `{ state with count: 1 }` is one that only keeps the old record, and
/// the pass knows it as it is.
fn block(body: &Body, id: ExprId) -> Option<(&[Step], ExprId)> {
    let Expr::Block { steps, value } = &body.expressions[id] else {
        return None;
    };
    new_record(body, id).is_none().then_some((steps, *value))
}

/// The fields of the record that `R { count: 1 }` or `{ state with count: 1 }` makes. The second is a block
/// that keeps the old record in a variable first.
pub(super) fn new_record(body: &Body, id: ExprId) -> Option<&[Field]> {
    let mut record = id;
    if let Expr::Block { steps, value } = &body.expressions[id]
        && let [kept] = steps.as_ref()
        && let Pattern::Variable(old, None) = body.patterns[kept.pattern]
        && tree::is_read(body, kept.value)
        && only_keeps(body, old, *value)
    {
        record = *value;
    }
    let Expr::Create {
        variant: None,
        fields,
        ..
    } = &body.expressions[record]
    else {
        return None;
    };
    Some(fields)
}

/// Whether a new record takes only fields from the old one that a block keeps, as in `R { a: old.a, b: 1 }`,
/// or changes them, as in `R { a: old.a.push(x) }`. In `R { a: all.a.push(old.b) }`, the argument needs the
/// variable as well, and it has to stay after the step that declares it.
fn only_keeps(body: &Body, old: VariableId, record: ExprId) -> bool {
    let Expr::Create { fields, .. } = &body.expressions[record] else {
        return false;
    };
    let is_old = |id| tree::root(body, id) == &Expr::Variable(old);
    fields.iter().all(|field| {
        let mut left = vec![field.value];
        if let Expr::Call { arguments, .. } | Expr::BuiltIn { arguments, .. } =
            &body.expressions[field.value]
            && let Some((first, others)) = arguments.split_first()
            && is_old(*first)
        {
            left = others.to_vec();
        } else if is_old(field.value) {
            return true;
        }
        while let Some(id) = left.pop() {
            if body.expressions[id] == Expr::Variable(old) {
                return false;
            }
            left.extend(
                tree::children(&body.expressions[id])
                    .iter()
                    .map(|link| link.expr),
            );
        }
        true
    })
}

/// The code that makes a value, and gives it to the variable at its ends.
fn moved(body: &mut Body, variable: VariableId, value: ExprId) -> ExprId {
    let mut expr = body.expressions[value].clone();
    if let Expr::Match { arms, .. } = &mut expr {
        for arm in arms {
            arm.value = moved(body, variable, arm.value);
        }
    } else if block(body, value).is_some()
        && let Expr::Block { value: end, .. } = &mut expr
    {
        *end = moved(body, variable, *end);
    } else if expr == Expr::Variable(variable) {
        return body.expressions.alloc(Expr::Literal(Literal::Unit));
    } else if let Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) | Expr::Panic(_) = expr {
        return value;
    } else {
        return body.expressions.alloc(Expr::Assign { variable, value });
    }
    body.expressions[value] = expr;
    value
}
