//! Whether a step can end without giving the variable its new value, after it changed an array in
//! place.
//!
//! `state = { ..state, items: state.items.push(1), count: f() }` changes `items` in place before
//! it calls `f`. If `f` panics in a test of `assert_panics`, or the step is left with `break` or an
//! operation whose clause does not resume, the variable keeps the old record, whose array changed
//! anyway. So nothing that can panic or leave the step may run after a change in place. A change
//! that cannot fail, and whose arguments do not change in between, may run after the other fields
//! instead, which then cannot see the difference.

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::tree::{self, Reach};
use crate::in_place::variables::Change;
use crate::tree::{Body, Expr, ExprId};

/// The fields of a new record in another order: their positions in the old order.
pub(super) struct Reorder {
    pub(super) create: ExprId,
    pub(super) order: Vec<usize>,
}

/// How the fields of the new record of a step are made, so that nothing fails after a change.
pub(super) enum Order {
    /// In their order.
    Kept,
    /// In another order.
    Moved(Reorder),
}

impl Order {
    pub(super) fn reorder(self) -> Option<Reorder> {
        match self {
            Self::Kept => None,
            Self::Moved(reorder) => Some(reorder),
        }
    }
}

/// A step that changes arrays in place.
pub(super) struct Step<'step> {
    pub(super) body: &'step Body,
    /// The value that the step gives the variable.
    pub(super) value: ExprId,
    pub(super) changes: &'step [Change],
    /// Code that runs after a change but cannot fail there, such as a read of an element whose
    /// position was read before.
    pub(super) safe: &'step [ExprId],
}

impl Step<'_> {
    /// The order of the fields of `create` in which no code that can fail or leave runs after a
    /// change, if there is one.
    pub(super) fn order(&self, create: ExprId) -> Option<Order> {
        if !self.leaves(None) {
            return Some(Order::Kept);
        }
        let Expr::Create { fields, .. } = &self.body.expressions[create] else {
            return None;
        };
        let is_moved = |value: &ExprId| self.is_movable(*value);
        let (moved, kept): (Vec<_>, Vec<_>) =
            (0..fields.len()).partition(|at| fields.get(*at).is_some_and(|f| is_moved(&f.value)));
        if moved.is_empty() {
            return None;
        }
        let order: Vec<usize> = kept.into_iter().chain(moved).collect();
        let reorder = Reorder { create, order };
        let leaves = self.leaves(Some(&reorder));
        (!leaves).then_some(Order::Moved(reorder))
    }

    /// Whether a field of the new record is a change that can run after the other fields.
    fn is_movable(&self, value: ExprId) -> bool {
        let mut changes = self.changes.iter();
        changes.any(|change| change.call == value && can_move(self.body, value, change.owned))
    }

    /// Whether code that can fail or leave runs after a change, with the fields of a record in
    /// another order.
    fn leaves(&self, reorder: Option<&Reorder>) -> bool {
        let mut has_changed = false;
        let mut left = vec![(self.value, false)];
        while let Some((expr, is_done)) = left.pop() {
            if !is_done {
                left.push((expr, true));
                let children = self.children(expr, reorder);
                left.extend(children.into_iter().rev().map(|child| (child, false)));
                continue;
            }
            let change = self.changes.iter().find(|change| change.call == expr);
            let fails = match change {
                Some(change) => !cannot_fail(change.owned),
                None => !self.safe.contains(&expr) && may_leave(&self.body.expressions[expr]),
            };
            if has_changed && fails {
                return true;
            }
            has_changed |= change.is_some();
        }
        false
    }

    /// The code inside of an expression that runs there, in its order.
    fn children(&self, expr: ExprId, reorder: Option<&Reorder>) -> Vec<ExprId> {
        let here = tree::children(&self.body.expressions[expr]).into_iter();
        let here: Vec<ExprId> = here
            .filter(|link| link.reach == Reach::Here)
            .map(|link| link.expr)
            .collect();
        match reorder {
            Some(reorder) if reorder.create == expr => {
                let at = |position: &usize| here.get(*position).copied();
                reorder.order.iter().filter_map(at).collect()
            }
            Some(_) | None => here,
        }
    }
}

/// Whether a change cannot fail and has arguments, other than the old array, that are constants or variables
/// that cannot change. Nobody can tell when such a change runs in a step.
pub(super) fn can_move(body: &Body, change: ExprId, owned: BuiltIn) -> bool {
    let (Expr::Call { arguments, .. } | Expr::BuiltIn { arguments, .. }) =
        &body.expressions[change]
    else {
        return false;
    };
    let mut others = arguments.iter().skip(1);
    cannot_fail(owned) && others.all(|at| is_constant(body, *at))
}

/// Whether code always has the same value in a step that does not change variables: a constant, a
/// variable that never changes, a field of one, or the order of the keys of a map.
pub(super) fn is_constant(body: &Body, mut expr: ExprId) -> bool {
    while let Expr::Field { value, .. } = &body.expressions[expr] {
        expr = *value;
    }
    if let Expr::Variable(variable) = &body.expressions[expr] {
        return !body.variables[*variable].is_mutable;
    }
    let expr = &body.expressions[expr];
    let is_order = matches!(expr, Expr::Function(used) if used.is_order());
    is_order || matches!(expr, Expr::Literal(_))
}

/// Whether the change of an array in place by a built-in function never panics.
pub(super) fn cannot_fail(function: BuiltIn) -> bool {
    matches!(
        function,
        BuiltIn::ArrayPushOwned
            | BuiltIn::ArrayConcatOwned
            | BuiltIn::ArrayTakeOwned
            | BuiltIn::Collection(
                CollectionOperation::ArrayInsertOwned
                    | CollectionOperation::TextAppendOwned
                    | CollectionOperation::ArrayRemoveOwned
                    | CollectionOperation::MapPutOwned
                    | CollectionOperation::MapWithoutOwned
            )
            | BuiltIn::ArrayPushHeld
            | BuiltIn::ArrayConcatHeld
    )
}

/// Whether an expression itself, without what is inside of it, can panic or leave the code
/// around it.
fn may_leave(expr: &Expr) -> bool {
    match expr {
        Expr::BuiltIn { function, .. } => !matches!(
            function,
            BuiltIn::ArrayLength
                | BuiltIn::ArrayShare
                | BuiltIn::ArrayRelease
                | BuiltIn::ArrayPush
                | BuiltIn::ArrayConcat
                | BuiltIn::ArrayTake
                | BuiltIn::Collection(
                    CollectionOperation::ArrayInsert
                        | CollectionOperation::TextAppend
                        | CollectionOperation::ArrayRemove
                        | CollectionOperation::MapPut
                        | CollectionOperation::MapNew
                        | CollectionOperation::MapWithout
                )
        ),
        Expr::Call { .. }
        | Expr::Apply { .. }
        | Expr::Arithmetic { .. }
        | Expr::Negate { .. }
        | Expr::Perform { .. }
        | Expr::Handle { .. }
        | Expr::Resume(_)
        | Expr::Defer { .. }
        | Expr::Try { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::Return(_)
        | Expr::Panic(_) => true,
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Block { .. }
        | Expr::Match { .. }
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Closure { .. }
        | Expr::Tuple(_)
        | Expr::Create { .. }
        | Expr::Array { .. }
        | Expr::List { .. }
        | Expr::Wrap { .. }
        | Expr::Element { .. }
        | Expr::Field { .. }
        | Expr::Compare { .. }
        | Expr::Not(_)
        | Expr::Text { .. }
        | Expr::Join(_)
        | Expr::Assign { .. }
        | Expr::Loop { .. } => false,
    }
}
