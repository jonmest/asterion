//! Finds the loop that `for pattern in items { body }` stands for (EXP-19).
//!
//! Core writes such a loop as steps for `items` and for the `state` that `Iter.start` gives, and a `loop`
//! around a `match` of `Iter.next` on them, whose first arm is `Some((item, next))`. The arm sets `state`
//! to `next` before the body, so that `continue` works. This finds that shape with the `start` and `next`
//! that the library has for its own collections, so that nobody has to call them and make an `Option` and
//! a pair in each round. Every other loop stays as it is written.

use crate::in_place;
use crate::pattern::Pattern;
use crate::traits::Used;
use crate::tree::{Arm, Body, Expr, ExprId, LoopId, PatternId, Step, VariableId};
use crate::whole::{Known, Walked};

/// The parts of a `for` loop.
#[derive(Debug, Clone, Copy)]
pub struct ForLoop {
    /// The step that keeps the items in a variable.
    pub kept: Step,
    /// That variable.
    pub items: VariableId,
    /// The variable with the state.
    pub state: VariableId,
    /// What each round gives to the body: a pattern that always fits.
    pub item: PatternId,
    /// The body.
    pub round: ExprId,
    /// What `break` and `continue` refer to.
    pub id: LoopId,
    /// What it goes through.
    pub kind: Walked,
}

impl Known {
    /// The loop that a `for` over a collection of the library is. `None` for any other steps.
    #[must_use]
    pub fn for_loop(&self, body: &Body, steps: &[Step], value: ExprId) -> Option<ForLoop> {
        let [kept, started] = steps else {
            return None;
        };
        let Pattern::Variable(items, None) = body.patterns[kept.pattern] else {
            return None;
        };
        let Pattern::Variable(state, None) = body.patterns[started.pattern] else {
            return None;
        };
        let start = call_on(body, started.value, &[items])?;
        let Expr::Loop { id, body: inside } = &body.expressions[value] else {
            return None;
        };
        let Expr::Match { value: asked, arms } = &body.expressions[*inside] else {
            return None;
        };
        let next = call_on(body, *asked, &[items, state])?;
        let kind = self.walked(start, next)?;
        let [found, others] = &arms[..] else {
            return None;
        };
        let (item, round) = found_item(body, found, state)?;
        let ends = body.patterns[others.pattern] == Pattern::Any
            && others.condition.is_none()
            && body.expressions[others.value] == Expr::Break(*id);
        let is_free = !mentions(body, round, &[items, state]);
        (ends && is_free).then_some(ForLoop {
            kept: *kept,
            items,
            state,
            item,
            round,
            id: *id,
            kind,
        })
    }
}

/// Whether code reads one of these variables, or gives it another value.
fn mentions(body: &Body, code: ExprId, variables: &[VariableId]) -> bool {
    let mut left = vec![code];
    while let Some(id) = left.pop() {
        let expr = &body.expressions[id];
        if let Expr::Variable(variable) | Expr::Assign { variable, .. } = expr
            && variables.contains(variable)
        {
            return true;
        }
        left.extend(in_place::children(expr).iter().map(|link| link.expr));
    }
    false
}

/// The function of a call whose arguments are exactly these variables.
fn call_on<'body>(
    body: &'body Body,
    call: ExprId,
    variables: &[VariableId],
) -> Option<&'body Used> {
    let Expr::Call {
        used, arguments, ..
    } = &body.expressions[call]
    else {
        return None;
    };
    let is_variable = |(argument, variable): (&ExprId, &VariableId)| matches!(&body.expressions[*argument], Expr::Variable(found) if found == variable);
    let same =
        arguments.len() == variables.len() && arguments.iter().zip(variables).all(is_variable);
    same.then_some(used)
}

/// The pattern of the item and the body of the arm
/// `Some((item, next)) => { state = next; body }`.
fn found_item(body: &Body, arm: &Arm, state: VariableId) -> Option<(PatternId, ExprId)> {
    let Pattern::Fields { variant, fields } = &body.patterns[arm.pattern] else {
        return None;
    };
    let [field] = &**fields else {
        return None;
    };
    let Pattern::Tuple(parts) = &body.patterns[field.pattern] else {
        return None;
    };
    let [item, next] = &**parts else {
        return None;
    };
    let Pattern::Variable(next, None) = &body.patterns[*next] else {
        return None;
    };
    let is_simple = always_fits(body, *item);
    let Expr::Block { steps, value } = &body.expressions[arm.value] else {
        return None;
    };
    let [only] = &**steps else {
        return None;
    };
    let Expr::Assign {
        variable,
        value: assigned,
    } = &body.expressions[only.value]
    else {
        return None;
    };
    let sets = matches!(&body.expressions[*assigned], Expr::Variable(from) if from == next)
        && *variable == state
        && matches!(body.patterns[only.pattern], Pattern::Any);
    let fits = variant.as_deref() == Some("Some") && arm.condition.is_none();
    (is_simple && sets && fits).then_some((*item, *value))
}

/// Whether a pattern fits every value of its type, so that the loop never ends because it does
/// not fit.
fn always_fits(body: &Body, pattern: PatternId) -> bool {
    match &body.patterns[pattern] {
        Pattern::Any | Pattern::Variable(_, None) => true,
        Pattern::Tuple(parts) => parts.iter().all(|part| always_fits(body, *part)),
        Pattern::Variable(_, Some(_))
        | Pattern::Literal(_)
        | Pattern::Array { .. }
        | Pattern::Fields { .. }
        | Pattern::Wrapped(_)
        | Pattern::Or(_) => false,
    }
}
