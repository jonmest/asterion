//! Which changes of arrays copy them in a native program too (EXP-07).
//!
//! A native program counts who has an array. If only one variable has it, that one gives it away before the change,
//! also to another function, and then the change is in place (decision 0108). For these, it is too late or too early:
//!
//! - an array in an array that the pass does not change in place, such as `cube[0][0]` in
//!   `cube[0][0] = cube[0][0].push(item)`: `cube[0]` has it too,
//! - an array that somebody else got before, who may still have it,
//! - a variable that a closure or a clause shares: its place keeps the array while the new one is made.
//!
//! JavaScript has no counts, so there each change that the compiler does not make in place copies.

use asterion_span::UnorderedMap;

use crate::in_place::refusals::added::Added;
use crate::in_place::refusals::found::Reason;
use crate::in_place::tree::Reach;
use crate::in_place::variables::Code;
use crate::tree::{ExprId, VariableId};
use crate::ty::Ty;

/// What a change that JavaScript copies does in a native program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Natively {
    /// It copies the array as well.
    Copies,
    /// It adds elements of this type, and the new array shares all others with the old one. Only if something in them
    /// can be closed as soon as nobody has it any more, it copies them (decision 0121).
    Shares(Ty),
    /// It changes the array in place, if nobody else has it.
    InPlace,
}

/// What has the array that a change gets, besides the change itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Held {
    /// Only the variable, which gives it away before the change.
    ByVariable,
    /// Something that keeps it during the change: an array around it, or a place that a closure shares.
    Longer,
}

/// What a change does. `added` says what the elements are if it only adds some.
pub(super) fn of(held: Held, reason: Reason, added: Option<Added>) -> Natively {
    let copies = match reason {
        Reason::GivenAway(_)
        | Reason::PositionChanges(_)
        | Reason::PositionComputed
        | Reason::TwoPositions => true,
        Reason::Untracked
        | Reason::InVariant
        | Reason::TooDeep
        | Reason::CallBetween
        | Reason::Chained
        | Reason::FailsAfter
        | Reason::InFunction(_)
        | Reason::CallsItself(_)
        | Reason::Other => held == Held::Longer,
    };
    match added {
        _ if !copies => Natively::InPlace,
        Some(Added::Known(element)) => Natively::Shares(element),
        // Nobody can say that it copies.
        Some(Added::Unknown) => Natively::InPlace,
        None => Natively::Copies,
    }
}

/// The variables of a body that a closure or a clause shares with the code around it. Each is looked at once.
#[derive(Default)]
pub(in crate::in_place) struct Shared(UnorderedMap<VariableId, bool>);

impl Shared {
    /// What has the array of a variable during a change.
    pub(super) fn held(&mut self, code: &Code<'_>, variable: VariableId) -> Held {
        if self.has(code, variable) {
            Held::Longer
        } else {
            Held::ByVariable
        }
    }

    pub(in crate::in_place) fn has(&mut self, code: &Code<'_>, variable: VariableId) -> bool {
        if let Some(known) = self.0.get(&variable) {
            return *known;
        }
        let reads = code.reads.get(&variable).into_iter().flatten();
        let changes = code.changes.get(&variable).into_iter().flatten();
        let block = code.declared_in(variable);
        let is_shared = reads
            .chain(changes)
            .any(|used| is_later(code, *used, block));
        self.0.insert(variable, is_shared);
        is_shared
    }
}

/// Whether the code between an expression and the block around it can run later, or from somewhere else.
fn is_later(code: &Code<'_>, mut expr: ExprId, block: Option<ExprId>) -> bool {
    while Some(expr) != block {
        let Some(link) = code.tree.link(expr) else {
            return false;
        };
        if link.reach == Reach::Later {
            return true;
        }
        expr = link.expr;
    }
    false
}
