//! Finds the loop that `for pattern in items { body }` stands for in Core (EXP-19).
//!
//! Core writes such a loop as steps for `items` and for the `state` that `Iter.start` gives, and
//! a `loop` around a `match` of `Iter.next` on them, whose first arm is `Some((item, next))`. The
//! arm sets `state` to `next` before the body, so that `continue` works. Only that shape, with the
//! `start` and `next` of the implementations of the library for `Range` of whole numbers, `Array`,
//! `List`, `Map`, and `Set` is lowered without the calls of `Iter` and without the `Option` and the pair that
//! each round makes. Every other loop is lowered as it is written.

use asterion_core::{
    Arm, Expr, ExprId, LoopId, Pattern, PatternId, Step, Used, VariableId, Walked,
};

use crate::code::children;
use crate::code::function::{Lowering, Valued};
use crate::problem::Lowered;

/// The parts of a `for` loop in Core.
#[derive(Debug, Clone, Copy)]
pub(super) struct ForLoop {
    /// The array, list, or range.
    pub(super) items: ExprId,
    /// What each round gives to the body: a variable or `_`.
    pub(super) item: PatternId,
    /// The body.
    pub(super) round: ExprId,
    /// What `break` and `continue` refer to.
    pub(super) id: LoopId,
    /// What it goes through.
    pub(super) kind: Walked,
}

impl<'core> Lowering<'_, 'core> {
    /// The loop that a `for` over a range of whole numbers, an array, or a list is, lowered without
    /// the calls of `Iter`. `None` for any other steps.
    pub(crate) fn known_loop(&mut self, steps: &[Step], value: ExprId) -> Lowered<Option<Valued>> {
        let Some(found) = self.recognized(steps, value) else {
            return Ok(None);
        };
        match found.kind {
            Walked::Range(integer) => self.counting_loop(&found, integer),
            Walked::Array => self.array_loop(&found),
            Walked::List => self.list_loop(&found),
            Walked::Map | Walked::Set => self.tree_loop(&found, found.kind),
        }
        .map(Some)
    }

    /// Recognizes the code that `for` becomes.
    fn recognized(&self, steps: &[Step], value: ExprId) -> Option<ForLoop> {
        let body = self.body;
        let [kept, started] = steps else {
            return None;
        };
        let Pattern::Variable(items, None) = &body.patterns[kept.pattern] else {
            return None;
        };
        let Pattern::Variable(state, None) = &body.patterns[started.pattern] else {
            return None;
        };
        let start = self.call_on(started.value, &[*items])?;
        let Expr::Loop { id, body: inside } = &body.expressions[value] else {
            return None;
        };
        let Expr::Match { value: asked, arms } = &body.expressions[*inside] else {
            return None;
        };
        let next = self.call_on(*asked, &[*items, *state])?;
        let kind = self.context.core.known.walked(start, next)?;
        let [found, others] = &arms[..] else {
            return None;
        };
        let (item, round) = self.found_item(found, *state)?;
        let ends = matches!(body.patterns[others.pattern], Pattern::Any)
            && others.condition.is_none()
            && matches!(&body.expressions[others.value], Expr::Break(ends) if ends == id);
        let free = !children::mentions(body, round, &[*items, *state]);
        (ends && free).then_some(ForLoop {
            items: kept.value,
            item,
            round,
            id: *id,
            kind,
        })
    }

    /// The function of a call whose arguments are exactly these variables.
    fn call_on(&self, call: ExprId, variables: &[VariableId]) -> Option<&'core Used> {
        let body = self.body;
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
    fn found_item(&self, arm: &Arm, state: VariableId) -> Option<(PatternId, ExprId)> {
        let body = self.body;
        let Pattern::Fields { variant, fields } = &body.patterns[arm.pattern] else {
            return None;
        };
        let [field] = &fields[..] else {
            return None;
        };
        let Pattern::Tuple(parts) = &body.patterns[field.pattern] else {
            return None;
        };
        let [item, next] = parts[..] else {
            return None;
        };
        let Pattern::Variable(next, None) = &body.patterns[next] else {
            return None;
        };
        let is_simple = self.always_fits(item);
        let Expr::Block { steps, value } = &body.expressions[arm.value] else {
            return None;
        };
        let [only] = &steps[..] else {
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
        (is_simple && sets && fits).then_some((item, *value))
    }

    /// Whether a pattern fits every value of its type, so that the loop never ends because it does
    /// not fit.
    fn always_fits(&self, pattern: PatternId) -> bool {
        match &self.body.patterns[pattern] {
            Pattern::Any | Pattern::Variable(_, None) => true,
            Pattern::Tuple(parts) => parts.iter().all(|part| self.always_fits(*part)),
            Pattern::Variable(_, Some(_))
            | Pattern::Literal(_)
            | Pattern::Array { .. }
            | Pattern::Fields { .. }
            | Pattern::Wrapped(_)
            | Pattern::Or(_) => false,
        }
    }
}

/// Whether a range includes its upper end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RangeEnd {
    /// `a..b`, without the upper end.
    Excluded,
    /// `a..=b`, with the upper end.
    Included,
}
