//! The loops that `for` becomes in Core over a range, an array, or a list (EXP-19).
//!
//! Core writes a `for` loop as two steps for the items and the state of `Iter`, around a loop of a
//! match of `Iter.next`. This file finds that shape when `start` and `next` are those of the
//! library's own `Range`, `Array`, and `List` implementations, so that the JavaScript target can
//! emit a counting or walking loop instead of calling `Iter`. Every other loop keeps the general
//! path.

use asterion_core::{
    Arm, Expr, ExprId, Integer, LoopId, Pattern, PatternId, Step, Used, VariableId, Walked,
};

use crate::code::children;
use crate::code::statements::Code;

/// What a loop goes through that is written without the calls of `Iter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A range of whole numbers of this type.
    Range(Integer),
    /// An array.
    Array,
    /// A list.
    List,
}

/// The parts of a `for` loop in Core.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ForLoop {
    /// The step that keeps the items in a variable.
    pub(crate) kept: Step,
    /// That variable.
    pub(crate) items: VariableId,
    /// What each round gives to the body: a variable or `_`.
    pub(crate) item: PatternId,
    /// The body.
    pub(crate) round: ExprId,
    /// What `break` and `continue` refer to.
    pub(crate) id: LoopId,
    /// What it goes through.
    pub(crate) kind: Kind,
}

impl Code<'_> {
    /// The loop that a `for` over a range of whole numbers, an array, or a list is. `None` for any
    /// other steps.
    pub(crate) fn known_loop(&self, steps: &[Step], value: ExprId) -> Option<ForLoop> {
        let [kept, started] = steps else {
            return None;
        };
        let Pattern::Variable(items, None) = &self.body.patterns[kept.pattern] else {
            return None;
        };
        let Pattern::Variable(state, None) = &self.body.patterns[started.pattern] else {
            return None;
        };
        let start = self.call_on(started.value, &[*items])?;
        let Expr::Loop { id, body: inside } = &self.body.expressions[value] else {
            return None;
        };
        let Expr::Match { value: asked, arms } = &self.body.expressions[*inside] else {
            return None;
        };
        let next = self.call_on(*asked, &[*items, *state])?;
        let kind = match self.shared.known.walked(start, next)? {
            Walked::Range(integer) => Kind::Range(integer),
            Walked::Array => Kind::Array,
            Walked::List => Kind::List,
            Walked::Map | Walked::Set => return None,
        };
        let [found, others] = &**arms else {
            return None;
        };
        let (item, round) = self.found_item(found, *state)?;
        let ends = matches!(self.body.patterns[others.pattern], Pattern::Any)
            && others.condition.is_none()
            && matches!(&self.body.expressions[others.value], Expr::Break(ends) if ends == id);
        let free = !children::mentions(self.body, round, &[*items, *state]);
        (ends && free).then_some(ForLoop {
            kept: *kept,
            items: *items,
            item,
            round,
            id: *id,
            kind,
        })
    }

    /// The function of a call whose arguments are exactly these variables.
    fn call_on(&self, call: ExprId, variables: &[VariableId]) -> Option<&Used> {
        let Expr::Call {
            used, arguments, ..
        } = &self.body.expressions[call]
        else {
            return None;
        };
        let is_variable = |(argument, variable): (&ExprId, &VariableId)| matches!(&self.body.expressions[*argument], Expr::Variable(found) if found == variable);
        let same =
            arguments.len() == variables.len() && arguments.iter().zip(variables).all(is_variable);
        same.then_some(used)
    }

    /// The pattern of the item and the body of the arm
    /// `Some((item, next)) => { state = next; body }`.
    fn found_item(&self, arm: &Arm, state: VariableId) -> Option<(PatternId, ExprId)> {
        let Pattern::Fields { variant, fields } = &self.body.patterns[arm.pattern] else {
            return None;
        };
        let [field] = &**fields else {
            return None;
        };
        let Pattern::Tuple(parts) = &self.body.patterns[field.pattern] else {
            return None;
        };
        let [item, next] = &**parts else {
            return None;
        };
        let Pattern::Variable(next, None) = &self.body.patterns[*next] else {
            return None;
        };
        let is_simple = self.always_fits(*item);
        let Expr::Block { steps, value } = &self.body.expressions[arm.value] else {
            return None;
        };
        let [only] = &**steps else {
            return None;
        };
        let Expr::Assign {
            variable,
            value: assigned,
        } = &self.body.expressions[only.value]
        else {
            return None;
        };
        let sets = matches!(&self.body.expressions[*assigned], Expr::Variable(from) if from == next)
            && *variable == state
            && matches!(self.body.patterns[only.pattern], Pattern::Any);
        let fits = variant.as_deref() == Some("Some") && arm.condition.is_none();
        (is_simple && sets && fits).then_some((*item, *value))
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
